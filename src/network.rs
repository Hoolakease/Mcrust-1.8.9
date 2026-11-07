use crate::{
    auth::Session,
    protocol::{self as p, Cfb8, Framer, Reader},
};
use anyhow::{bail, ensure, Context, Result};
use rsa::{pkcs8::DecodePublicKey, Pkcs1v15Encrypt, RsaPublicKey};
use std::{
    io::{Read, Write},
    net::{TcpStream, ToSocketAddrs},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, Sender, SyncSender},
        Arc,
    },
    time::{Duration, Instant},
};

#[derive(Clone, Debug)]
pub struct Address {
    pub host: String,
    pub port: u16,
}
impl Address {
    pub fn parse(input: &str) -> Result<Self> {
        let input = input.trim();
        ensure!(!input.is_empty(), "Enter a server address");
        let (host, port) = if input.starts_with('[') {
            let end = input.find(']').context("Invalid bracketed IPv6 address")?;
            let rest = &input[end + 1..];
            let port = if rest.is_empty() {
                25565
            } else {
                rest.strip_prefix(':').context("Invalid port")?.parse()?
            };
            (input[1..end].to_owned(), port)
        } else if input.matches(':').count() == 1 {
            let (h, port) = input.rsplit_once(':').unwrap();
            (h.to_owned(), port.parse()?)
        } else {
            (input.to_owned(), 25565)
        };
        ensure!(
            !host.is_empty() && host.encode_utf16().count() <= 255 && port != 0,
            "Invalid server address"
        );
        Ok(Self { host, port })
    }
    fn connect(&self) -> Result<TcpStream> {
        // Explicit port and literal host connection. DNS SRV routing is not ported yet.
        let addrs = (self.host.as_str(), self.port)
            .to_socket_addrs()
            .context("Server DNS lookup failed")?;
        let mut last = None;
        for address in addrs {
            match TcpStream::connect_timeout(&address, Duration::from_secs(5)) {
                Ok(s) => {
                    s.set_nodelay(true)?;
                    s.set_write_timeout(Some(Duration::from_secs(10)))?;
                    s.set_read_timeout(Some(Duration::from_secs(15)))?;
                    return Ok(s);
                }
                Err(e) => last = Some(e),
            }
        }
        bail!(
            "Cannot connect to {}:{}: {}",
            self.host,
            self.port,
            last.map(|e| e.to_string())
                .unwrap_or("no DNS addresses".into())
        )
    }
}

struct Wire {
    stream: TcpStream,
    encrypt: Option<Cfb8>,
    decrypt: Option<Cfb8>,
    threshold: Option<usize>,
}
impl Wire {
    fn new(stream: TcpStream) -> Self {
        Self {
            stream,
            encrypt: None,
            decrypt: None,
            threshold: None,
        }
    }
    fn send(&mut self, packet: &[u8]) -> Result<()> {
        let mut frame = p::frame(packet, self.threshold)?;
        if let Some(c) = &mut self.encrypt {
            c.apply(&mut frame, false);
        }
        self.stream.write_all(&frame)?;
        Ok(())
    }
    fn exact(&mut self, data: &mut [u8]) -> Result<()> {
        self.stream.read_exact(data)?;
        if let Some(c) = &mut self.decrypt {
            c.apply(data, true);
        }
        Ok(())
    }
    fn receive(&mut self) -> Result<Vec<u8>> {
        let mut len = 0usize;
        for i in 0..3 {
            let mut b = [0];
            self.exact(&mut b)?;
            len |= ((b[0] & 127) as usize) << (7 * i);
            if b[0] & 128 == 0 {
                ensure!(len > 0 && len <= p::MAX_PACKET, "Invalid packet length");
                let mut body = vec![0; len];
                self.exact(&mut body)?;
                return p::inflate(&body, self.threshold);
            }
        }
        bail!("Frame prefix exceeds three bytes")
    }
    fn set_compression(&mut self, r: &mut Reader<'_>) -> Result<()> {
        let t = r.varint()?;
        self.threshold = if t < 0 { None } else { Some(t as usize) };
        Ok(())
    }
}

pub fn ping(address: &Address) -> Result<serde_json::Value> {
    let mut w = Wire::new(address.connect()?);
    w.send(&p::handshake(&address.host, address.port, 1))?;
    w.send(&[0])?;
    let packet = w.receive()?;
    let mut r = Reader::new(&packet);
    ensure!(r.varint()? == 0, "Unexpected status response");
    let mut status: serde_json::Value = serde_json::from_str(&r.string(32767)?)?;
    let mut ping = vec![1];
    ping.extend(0i64.to_be_bytes());
    let start = Instant::now();
    w.send(&ping)?;
    let packet = w.receive()?;
    let mut r = Reader::new(&packet);
    ensure!(r.varint()? == 1 && r.i64()? == 0, "Invalid ping response");
    status["latency_ms"] = serde_json::json!(start.elapsed().as_millis());
    Ok(status)
}

pub enum Event {
    Status(String),
    Login { uuid: String, name: String },
    Packet(Vec<u8>),
    Disconnected(String),
}
pub enum Command {
    Packet(Vec<u8>),
}
pub struct Connection {
    pub tx: Sender<Command>,
    pub rx: Receiver<Event>,
    cancel: Arc<AtomicBool>,
}
impl Drop for Connection {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}
impl Connection {
    pub fn start(address: Address, name: String, session: Option<Session>) -> Self {
        let (tx, commands) = mpsc::channel();
        let (events, rx) = mpsc::sync_channel(512);
        let cancel = Arc::new(AtomicBool::new(false));
        let worker_cancel = cancel.clone();
        std::thread::spawn(move || {
            if let Err(e) = run(address, name, session, commands, &events, &worker_cancel) {
                let _ = events.send(Event::Disconnected(format!("{e:#}")));
            }
        });
        Self { tx, rx, cancel }
    }
    pub fn send(&self, packet: Vec<u8>) {
        let _ = self.tx.send(Command::Packet(packet));
    }
}

fn run(
    address: Address,
    name: String,
    session: Option<Session>,
    commands: Receiver<Command>,
    events: &SyncSender<Event>,
    cancel: &AtomicBool,
) -> Result<()> {
    ensure!(
        !name.is_empty()
            && name.len() <= 16
            && name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_'),
        "Username must contain 1–16 letters, digits or underscores"
    );
    events.send(Event::Status("Connecting…".into()))?;
    let mut wire = Wire::new(address.connect()?);
    wire.send(&p::handshake(&address.host, address.port, 2))?;
    let mut start = vec![0];
    p::string(&name, &mut start);
    wire.send(&start)?;
    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        ensure!(!cancel.load(Ordering::Relaxed), "Connection canceled");
        ensure!(Instant::now() < deadline, "Login timed out");
        let packet = wire.receive()?;
        let mut r = Reader::new(&packet);
        match r.varint()? {
            0 => bail!("Server rejected login: {}", chat_text(&r.string(32767)?)),
            1 => {
                let session = session
                    .as_ref()
                    .context("This server requires Microsoft sign-in; sign in before joining")?;
                let server_id = r.string(20)?;
                let key = r.bytes(4096)?.to_vec();
                let token = r.bytes(4096)?.to_vec();
                let public =
                    RsaPublicKey::from_public_key_der(&key).context("Invalid server RSA key")?;
                let secret: [u8; 16] = rand::random();
                events.send(Event::Status("Authenticating Minecraft session…".into()))?;
                session.join(&p::server_hash(&server_id, &secret, &key))?;
                let mut response = vec![1];
                let mut rng = rand::thread_rng();
                p::bytes(
                    &public.encrypt(&mut rng, Pkcs1v15Encrypt, &secret)?,
                    &mut response,
                );
                p::bytes(
                    &public.encrypt(&mut rng, Pkcs1v15Encrypt, &token)?,
                    &mut response,
                );
                wire.send(&response)?;
                wire.encrypt = Some(Cfb8::new(secret));
                wire.decrypt = Some(Cfb8::new(secret));
            }
            2 => {
                let uuid = r.string(36)?;
                let name = r.string(16)?;
                events.send(Event::Login { uuid, name })?;
                break;
            }
            3 => wire.set_compression(&mut r)?,
            id => bail!("Unexpected login packet 0x{id:02x}"),
        }
    }
    wire.stream
        .set_read_timeout(Some(Duration::from_millis(10)))?;
    let mut framer = Framer::default();
    let mut buffer = [0u8; 65536];
    let mut last_rx = Instant::now();
    while !cancel.load(Ordering::Relaxed) {
        for command in commands.try_iter().take(256) {
            match command {
                Command::Packet(packet) => wire.send(&packet)?,
            }
        }
        match wire.stream.read(&mut buffer) {
            Ok(0) => bail!("Server closed the connection"),
            Ok(n) => {
                last_rx = Instant::now();
                if let Some(c) = &mut wire.decrypt {
                    c.apply(&mut buffer[..n], true);
                }
                framer.push(&buffer[..n])?;
            }
            Err(e)
                if matches!(
                    e.kind(),
                    std::io::ErrorKind::TimedOut | std::io::ErrorKind::WouldBlock
                ) => {}
            Err(e) => return Err(e.into()),
        }
        ensure!(
            last_rx.elapsed() < Duration::from_secs(40),
            "Server timed out"
        );
        while let Some(body) = framer.next_frame()? {
            let packet = p::inflate(&body, wire.threshold)?;
            let mut r = Reader::new(&packet);
            let id = r.varint()?;
            match id {
                0x00 => {
                    let keepalive = r.varint()?;
                    let mut response = vec![0];
                    p::varint(keepalive, &mut response);
                    wire.send(&response)?;
                }
                0x01 => {
                    // C15 settings and C17 vanilla brand as in NetHandlerPlayClient.handleJoinGame.
                    let mut settings = vec![0x15];
                    p::string("en_US", &mut settings);
                    settings.extend([8, 0, 1, 127]);
                    wire.send(&settings)?;
                    let mut brand = vec![0x17];
                    p::string("MC|Brand", &mut brand);
                    p::string("vanilla", &mut brand);
                    wire.send(&brand)?;
                    events.send(Event::Packet(packet))?;
                }
                0x32 => {
                    let window = r.u8()?;
                    let action = r.i16()?;
                    let accepted = r.bool()?;
                    if !accepted {
                        let mut out = vec![0x0f, window];
                        out.extend(action.to_be_bytes());
                        out.push(1);
                        wire.send(&out)?;
                    }
                }
                0x40 => bail!("Disconnected: {}", chat_text(&r.string(32767)?)),
                0x46 => wire.set_compression(&mut r)?,
                0x48 => {
                    let _url = r.string(32767)?;
                    let hash = r.string(40)?;
                    let mut out = vec![0x19];
                    p::string(&hash, &mut out);
                    p::varint(1, &mut out);
                    wire.send(&out)?;
                }
                _ => events.send(Event::Packet(packet))?,
            }
        }
    }
    Ok(())
}

pub fn movement(pos: [f64; 3], yaw: f32, pitch: f32, ground: bool) -> Vec<u8> {
    let mut p = vec![6];
    for n in pos {
        p.extend(n.to_be_bytes());
    }
    p.extend(yaw.to_be_bytes());
    p.extend(pitch.to_be_bytes());
    p.push(ground as u8);
    p
}
/// EntityPlayerSP.onUpdateWalkingPlayer packet selection and 20-tick refresh.
#[derive(Default)]
pub struct MovementTracker {
    last: [f64; 3],
    yaw: f32,
    pitch: f32,
    ticks: u32,
}
impl MovementTracker {
    pub fn packet(&mut self, pos: [f64; 3], yaw: f32, pitch: f32, ground: bool) -> Vec<u8> {
        let distance = pos
            .into_iter()
            .zip(self.last)
            .map(|(a, b)| (a - b) * (a - b))
            .sum::<f64>();
        let moving = distance > 9.0e-4 || self.ticks >= 20;
        let looking = yaw != self.yaw || pitch != self.pitch;
        let mut packet = vec![match (moving, looking) {
            (true, true) => 6,
            (true, false) => 4,
            (false, true) => 5,
            _ => 3,
        }];
        if moving {
            for n in pos {
                packet.extend(n.to_be_bytes());
            }
        }
        if looking {
            packet.extend(yaw.to_be_bytes());
            packet.extend(pitch.to_be_bytes());
        }
        packet.push(ground as u8);
        self.ticks += 1;
        if moving {
            self.last = pos;
            self.ticks = 0;
        }
        if looking {
            self.yaw = yaw;
            self.pitch = pitch;
        }
        packet
    }
}
pub fn chat(message: &str) -> Vec<u8> {
    let mut p = vec![1];
    p::string(message, &mut p);
    p
}
pub fn entity_action(entity: i32, action: i32) -> Vec<u8> {
    let mut packet = vec![0x0b];
    p::varint(entity, &mut packet);
    p::varint(action, &mut packet);
    p::varint(0, &mut packet);
    packet
}
pub fn chat_text(s: &str) -> String {
    fn visit(v: &serde_json::Value, out: &mut String) {
        match v {
            serde_json::Value::String(s) => out.push_str(s),
            serde_json::Value::Array(a) => {
                for v in a {
                    visit(v, out)
                }
            }
            serde_json::Value::Object(o) => {
                if let Some(s) = o.get("text").and_then(|v| v.as_str()) {
                    out.push_str(s);
                }
                if let Some(s) = o.get("translate").and_then(|v| v.as_str()) {
                    out.push_str(s);
                    if let Some(with) = o.get("with") {
                        out.push(' ');
                        visit(with, out);
                    }
                }
                if let Some(extra) = o.get("extra") {
                    visit(extra, out);
                }
            }
            _ => {}
        }
    }
    let Ok(v) = serde_json::from_str(s) else {
        return s.to_owned();
    };
    let mut out = String::new();
    visit(&v, &mut out);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn vanilla_walking_packet_selection() {
        let mut t = MovementTracker::default();
        assert_eq!(t.packet([0., 64., 0.], 0., 0., true)[0], 4);
        assert_eq!(t.packet([0., 64., 0.], 90., 0., true)[0], 5);
        assert_eq!(t.packet([0., 64., 0.], 90., 0., true), [3, 1]);
        for _ in 0..18 {
            assert_eq!(t.packet([0., 64., 0.], 90., 0., true), [3, 1]);
        }
        assert_eq!(t.packet([0., 64., 0.], 90., 0., true)[0], 4);
        assert_eq!(t.packet([1., 64., 0.], 91., 0., true)[0], 6);
    }
    #[test]
    fn sprint_action_bytes() {
        assert_eq!(entity_action(300, 3), [0x0b, 0xac, 2, 3, 0]);
    }
    #[test]
    fn address_parsing() {
        assert_eq!(Address::parse("localhost").unwrap().port, 25565);
        assert_eq!(Address::parse("[::1]:12345").unwrap().host, "::1");
        assert_eq!(Address::parse("::1").unwrap().port, 25565);
        assert!(Address::parse("bad:0").is_err());
        assert!(Address::parse("host:65536").is_err());
    }
    #[test]
    fn chat_components() {
        assert_eq!(
            chat_text(r#"{"text":"Hello ","extra":[{"text":"world"}]}"#),
            "Hello world"
        );
    }
}
