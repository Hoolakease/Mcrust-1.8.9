//! Real TCP integration tests, with an independent minimal protocol-47 server.
use mcrust::{
    network::{Address, Connection, Event},
    protocol::{self as p, Reader},
};
use std::{
    io::{Read, Write},
    net::{TcpListener, TcpStream},
    time::Duration,
};

fn send(s: &mut TcpStream, packet: &[u8], threshold: Option<usize>) {
    s.write_all(&p::frame(packet, threshold).unwrap()).unwrap();
}
fn receive(s: &mut TcpStream, threshold: Option<usize>) -> Vec<u8> {
    let mut n = 0;
    for i in 0..3 {
        let mut b = [0];
        s.read_exact(&mut b).unwrap();
        n |= ((b[0] & 127) as usize) << (7 * i);
        if b[0] & 128 == 0 {
            let mut body = vec![0; n];
            s.read_exact(&mut body).unwrap();
            return p::inflate(&body, threshold).unwrap();
        }
    }
    panic!("bad length")
}

#[test]
fn login_compression_keepalive_and_client_brand_over_tcp() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let server = std::thread::spawn(move || {
        let (mut s, _) = listener.accept().unwrap();
        s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        let packet = receive(&mut s, None);
        let mut r = Reader::new(&packet);
        assert_eq!(r.varint().unwrap(), 0);
        assert_eq!(r.varint().unwrap(), 47);
        assert_eq!(r.string(255).unwrap(), "127.0.0.1");
        assert_eq!(r.u16().unwrap(), port);
        assert_eq!(r.varint().unwrap(), 2);
        let packet = receive(&mut s, None);
        let mut r = Reader::new(&packet);
        assert_eq!(r.varint().unwrap(), 0);
        assert_eq!(r.string(16).unwrap(), "RustPlayer");
        send(&mut s, &[3, 16], None);
        let mut login = vec![2];
        p::string("00000000-0000-0000-0000-000000000001", &mut login);
        p::string("RustPlayer", &mut login);
        send(&mut s, &login, Some(16));
        let mut join = vec![1];
        join.extend(5i32.to_be_bytes());
        join.extend([1, 0, 2, 20]);
        p::string("default", &mut join);
        join.push(0);
        send(&mut s, &join, Some(16));
        // A split frame length and body exercises incremental stream handling.
        let mut keep = vec![0];
        p::varint(123456, &mut keep);
        let frame = p::frame(&keep, Some(16)).unwrap();
        for b in frame {
            s.write_all(&[b]).unwrap();
            std::thread::sleep(Duration::from_millis(1));
        }
        let settings = receive(&mut s, Some(16));
        assert_eq!(settings[0], 0x15);
        let mut r = Reader::new(&settings[1..]);
        assert_eq!(r.string(16).unwrap(), "en_US");
        assert_eq!(r.take(4).unwrap(), [8, 0, 1, 127]);
        let brand = receive(&mut s, Some(16));
        let mut r = Reader::new(&brand);
        assert_eq!(r.varint().unwrap(), 0x17);
        assert_eq!(r.string(20).unwrap(), "MC|Brand");
        assert_eq!(r.string(20).unwrap(), "vanilla");
        assert_eq!(receive(&mut s, Some(16)), keep);
        let mut disconnect = vec![0x40];
        p::string(r#"{"text":"loopback test complete"}"#, &mut disconnect);
        send(&mut s, &disconnect, Some(16));
    });
    let c = Connection::start(
        Address::parse(&format!("127.0.0.1:{port}")).unwrap(),
        "RustPlayer".into(),
        None,
    );
    let mut logged_in = false;
    let mut joined = false;
    loop {
        match c.rx.recv_timeout(Duration::from_secs(10)).unwrap() {
            Event::Login { name, .. } => {
                assert_eq!(name, "RustPlayer");
                logged_in = true
            }
            Event::Packet(p) => {
                if p[0] == 1 {
                    joined = true
                }
            }
            Event::Disconnected(s) => {
                assert!(s.contains("loopback test complete"), "{s}");
                break;
            }
            _ => {}
        }
    }
    assert!(logged_in && joined);
    server.join().unwrap();
}

#[test]
fn server_status_and_ping_over_tcp() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let server = std::thread::spawn(move || {
        let (mut s, _) = listener.accept().unwrap();
        s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        let handshake = receive(&mut s, None);
        assert_eq!(*handshake.last().unwrap(), 1);
        assert_eq!(receive(&mut s, None), [0]);
        let mut status = vec![0];
        p::string(
            r#"{"version":{"name":"1.8.9","protocol":47},"players":{"max":20,"online":0},"description":{"text":"Local"}}"#,
            &mut status,
        );
        send(&mut s, &status, None);
        let ping = receive(&mut s, None);
        assert_eq!(ping.len(), 9);
        assert_eq!(ping[0], 1);
        send(&mut s, &ping, None);
    });
    let status =
        mcrust::network::ping(&Address::parse(&format!("127.0.0.1:{port}")).unwrap()).unwrap();
    assert_eq!(status["version"]["protocol"], 47);
    assert!(status["latency_ms"].is_number());
    server.join().unwrap();
}
