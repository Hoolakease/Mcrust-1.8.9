mod assets;
mod entity_models;
mod hud;
mod menus;
mod renderer;
use anyhow::{Context, Result};
use clap::Parser;
use mcrust::{
    auth::{self, Session},
    network::{self, Address, Connection, Event as NetEvent},
    physics::{Input, Player},
    protocol::{self as p, Reader, Slot},
    world::World,
};
use std::{
    collections::{HashMap, HashSet, VecDeque},
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver},
        Arc,
    },
    time::{Duration, Instant},
};
use winit::{
    event::{DeviceEvent, ElementState, Event, MouseButton, MouseScrollDelta, WindowEvent},
    event_loop::{ControlFlow, EventLoop},
    keyboard::{KeyCode, PhysicalKey},
    window::{CursorGrabMode, WindowBuilder},
};
const SANDBOX_ITEMS: [u16; 9] = [1, 2, 3, 4, 5, 17, 20, 45, 267];

#[derive(Parser)]
#[command(
    version,
    about = "Minecraft 1.8.9 Rust/Vulkan port — incomplete development client"
)]
struct Args {
    #[arg(long, default_value = "assets")]
    assets: PathBuf,
    #[arg(long)]
    server: Option<String>,
    #[arg(long)]
    online: bool,
    #[arg(long, env = "MCRUST_CLIENT_ID")]
    client_id: Option<String>,
    #[arg(long, default_value = "RustPlayer")]
    username: String,
    #[arg(long)]
    demo: bool,
    #[arg(long, value_name = "HOST[:PORT]")]
    ping: Option<String>,
    #[arg(long)]
    check_vulkan: bool,
    /// Exit after this number of rendered frames (for smoke tests).
    #[arg(long)]
    frames: Option<u64>,
    /// Save the final rendered frame as PNG; use with --frames.
    #[arg(long)]
    screenshot: Option<PathBuf>,
    #[arg(long)]
    screen: Option<String>,
    #[arg(long)]
    entity_gallery: bool,
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(default)]
struct Config {
    server: String,
    client_id: String,
    username: String,
    fov: f32,
    distance: i32,
    sensitivity: f32,
    invert_mouse: bool,
    saturation: f32,
}
impl Default for Config {
    fn default() -> Self {
        Self {
            server: "localhost:25565".into(),
            client_id: String::new(),
            username: "RustPlayer".into(),
            fov: 70.0,
            distance: 8,
            sensitivity: 0.5,
            invert_mouse: false,
            saturation: 1.0,
        }
    }
}
enum AuthMessage {
    Progress(String),
    Done(Result<Session>),
}
enum MenuAction {
    Open(menus::Screen),
    Resume,
    Sandbox,
    Connect,
    Disconnect,
    Quit,
    Login,
    SelectAccount(usize),
    Offline,
    SignOut,
    CancelAuth,
    Done,
}
struct BlockHit {
    target: [i32; 3],
    adjacent: [i32; 3],
    face: u8,
    hit: [f32; 3],
}
struct Game {
    persist_settings: bool,
    account_store_loaded: bool,
    assets: assets::Assets,
    world: World,
    player: Player,
    render_player: Player,
    previous_position: glam::DVec3,
    renderer: renderer::Renderer,
    gui: egui::Context,
    hud: hud::Hud,
    menus: menus::Menus,
    screen: menus::Screen,
    menu_parent: menus::Screen,
    quit: bool,
    accounts: Vec<Session>,
    account_scroll: usize,
    entities: mcrust::entity::Entities,
    models: entity_models::Models,
    hand_swing: u8,
    equipped_item: Option<(u16, u16)>,
    equip_progress: f32,
    previous_equip_progress: f32,
    skins: mcrust::skin::Skins,
    own_uuid: [u8; 16],
    movement: network::MovementTracker,
    gui_state: egui_winit::State,
    config: Config,
    session: Option<Session>,
    connection: Option<Connection>,
    auth_rx: Option<Receiver<AuthMessage>>,
    auth_cancel: Arc<AtomicBool>,
    menu: bool,
    sandbox: bool,
    grabbed: bool,
    keys: HashSet<KeyCode>,
    status: String,
    chat: VecDeque<String>,
    chat_open: bool,
    chat_input: String,
    last_tick: Instant,
    last_frame: Instant,
    fps: f32,
    debug: bool,
    packets: HashMap<i32, u64>,
    health: f32,
    food: i32,
    hotbar: [Option<Slot>; 9],
    selected: usize,
    entity_id: i32,
    was_sprinting: bool,
    was_sneaking: bool,
    gamemode: u8,
    auto_join: bool,
    frames: u64,
}
impl Game {
    fn new(window: Arc<winit::window::Window>, args: &Args) -> Result<Self> {
        let assets = assets::Assets::load(&args.assets)?;
        println!(
            "Assets loaded; {} metadata model fallbacks",
            assets.missing_models
        );
        let mut renderer = pollster::block_on(renderer::Renderer::new(window.clone(), &assets))?;
        let mut config: Config = std::fs::read("config.local.json")
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        if let Some(id) = &args.client_id {
            config.client_id = id.clone();
        }
        if let Some(server) = &args.server {
            config.server = server.clone();
        }
        if args.username != "RustPlayer" {
            config.username = args.username.clone();
        }
        renderer.fov = config.fov.clamp(30., 110.);
        renderer.distance = config.distance.clamp(2, 16);
        renderer.saturation = config.saturation.clamp(0.0, 2.0);
        let gui = egui::Context::default();
        gui.set_visuals(egui::Visuals::dark());
        let hud = hud::Hud::load(&gui, &args.assets)?;
        let menus = menus::Menus::load(&gui, &args.assets)?;
        let models = entity_models::Models::load()?;
        let gui_state = egui_winit::State::new(
            gui.clone(),
            egui::ViewportId::ROOT,
            window.as_ref(),
            Some(window.scale_factor() as f32),
            None,
        );
        let mut player = Player {
            ready: true,
            can_fly: true,
            ..Default::default()
        };
        player.pitch = 12.0;
        player.yaw = 140.0;
        let (accounts, account_store_loaded, initial_status) =
            match mcrust::account_store::load(std::path::Path::new("accounts.local.json")) {
                Ok(accounts) => (
                    accounts,
                    true,
                    "Development client — Minecraft 1.8.9 parity is incomplete".into(),
                ),
                Err(e) => (
                    Vec::new(),
                    false,
                    format!("Cannot load saved accounts: {e}. Existing file will be preserved."),
                ),
            };
        let mut game = Self {
            persist_settings: args.frames.is_none(),
            account_store_loaded,
            assets,
            world: World::sandbox(),
            render_player: player.clone(),
            previous_position: player.position,
            player,
            renderer,
            gui,
            hud,
            menus,
            screen: match args.screen.as_deref() {
                Some("options") => menus::Screen::Options,
                Some("controls") => menus::Screen::Controls,
                Some("video") => menus::Screen::Video,
                Some("accounts") => menus::Screen::Accounts,
                Some("multiplayer") => menus::Screen::Multiplayer,
                _ => menus::Screen::Main,
            },
            quit: false,
            menu_parent: menus::Screen::Main,
            accounts,
            account_scroll: 0,
            entities: Default::default(),
            models,
            hand_swing: 0,
            equipped_item: None,
            equip_progress: 0.0,
            previous_equip_progress: 0.0,
            skins: mcrust::skin::Skins::new(args.assets.join("skins")),
            own_uuid: [0; 16],
            movement: Default::default(),
            gui_state,
            config,
            session: None,
            connection: None,
            auth_rx: None,
            auth_cancel: Arc::new(AtomicBool::new(false)),
            menu: !args.demo && !args.entity_gallery,
            sandbox: true,
            grabbed: false,
            keys: HashSet::new(),
            status: initial_status,
            chat: VecDeque::new(),
            chat_open: false,
            chat_input: String::new(),
            last_tick: Instant::now(),
            last_frame: Instant::now(),
            fps: 0.,
            debug: false,
            packets: HashMap::new(),
            health: 20.,
            food: 20,
            hotbar: std::array::from_fn(|_| None),
            selected: 0,
            entity_id: 0,
            was_sprinting: false,
            was_sneaking: false,
            gamemode: 1,
            auto_join: false,
            frames: 0,
        };
        if args.server.is_some() {
            if args.online {
                game.auto_join = true;
                game.start_auth();
            } else {
                game.connect();
            }
        }
        if args.entity_gallery {
            game.gallery();
        }
        Ok(game)
    }
    fn save_config(&mut self) {
        if !self.persist_settings {
            return;
        }
        self.config.fov = self.renderer.fov;
        self.config.distance = self.renderer.distance;
        self.config.saturation = self.renderer.saturation;
        if let Ok(data) = serde_json::to_vec_pretty(&self.config) {
            if let Err(e) = std::fs::write("config.local.json", data) {
                self.status = format!("Cannot save settings: {e}");
            }
        }
    }
    fn start_auth(&mut self) {
        if self.auth_rx.is_some() {
            return;
        }
        let id = self.config.client_id.trim().to_owned();
        let (tx, rx) = mpsc::channel();
        let cancel = Arc::new(AtomicBool::new(false));
        self.auth_cancel = cancel.clone();
        self.auth_rx = Some(rx);
        std::thread::spawn(move || {
            let progress = |s| {
                let _ = tx.send(AuthMessage::Progress(s));
            };
            let result = if id.is_empty() {
                auth::login_browser(&cancel, progress)
            } else {
                auth::login(&id, &cancel, progress)
            };
            let _ = tx.send(AuthMessage::Done(result));
        });
    }
    fn select_account(&mut self, index: usize) {
        let Some(session) = self.accounts.get(index).cloned() else {
            return;
        };
        if self.auth_rx.is_some() {
            return;
        }
        self.disconnect_game();
        if session.valid() {
            self.status = format!("Selected {}", session.name);
            self.session = Some(session);
            return;
        }
        let (tx, rx) = mpsc::channel();
        let cancel = Arc::new(AtomicBool::new(false));
        self.auth_cancel = cancel.clone();
        self.auth_rx = Some(rx);
        std::thread::spawn(move || {
            let mut result = auth::refresh(&session, |s| {
                let _ = tx.send(AuthMessage::Progress(s));
            });
            if cancel.load(Ordering::Relaxed) {
                result = Err(anyhow::anyhow!("Account refresh canceled"));
            }
            let _ = tx.send(AuthMessage::Done(result));
        });
    }
    fn disconnect_game(&mut self) {
        self.connection = None;
        self.entities = Default::default();
        self.world = Default::default();
        self.renderer.clear();
        self.player.ready = false;
        self.sandbox = false;
        self.keys.clear();
        self.hotbar = std::array::from_fn(|_| None);
        self.equipped_item = None;
        self.menu = true;
        if self.menu_parent == menus::Screen::Pause {
            self.menu_parent = menus::Screen::Main;
        }
    }
    fn connect(&mut self) {
        if let Some(index) = self
            .session
            .as_ref()
            .filter(|s| !s.valid())
            .and_then(|s| self.accounts.iter().position(|a| a.uuid == s.uuid))
        {
            self.auto_join = true;
            self.select_account(index);
            return;
        }
        match Address::parse(&self.config.server) {
            Ok(address) => {
                self.connection.take();
                let name = self
                    .session
                    .as_ref()
                    .map(|s| s.name.clone())
                    .unwrap_or_else(|| self.config.username.clone());
                self.connection = Some(Connection::start(address, name, self.session.clone()));
                self.entities = Default::default();
                self.world = World::default();
                self.renderer.clear();
                self.player = Player::default();
                self.movement = Default::default();
                self.previous_position = self.player.position;
                self.was_sneaking = false;
                self.was_sprinting = false;
                self.sandbox = false;
                self.menu = true;
                self.screen = menus::Screen::Connecting;
                self.status = "Connecting…".into();
                self.hotbar = std::array::from_fn(|_| None);
                self.equipped_item = None;
                self.equip_progress = 0.0;
                self.previous_equip_progress = 0.0;
                self.chat.clear();
                self.packets.clear();
            }
            Err(e) => self.status = e.to_string(),
        }
    }
    fn sandbox(&mut self) {
        self.connection = None;
        self.entities = Default::default();
        self.world = World::sandbox();
        self.renderer.clear();
        self.player = Player {
            ready: true,
            can_fly: true,
            ..Default::default()
        };
        self.previous_position = self.player.position;
        self.sandbox = true;
        self.menu = false;
        self.gamemode = 1;
        self.status = "Local sandbox — sample terrain, not vanilla world generation".into();
    }
    fn gallery(&mut self) {
        use mcrust::entity::{Entity, Kind};
        self.sandbox();
        self.player.position = glam::DVec3::new(0., 75., -20.);
        self.player.flying = true;
        self.player.yaw = 0.;
        self.player.pitch = 20.;
        self.previous_position = self.player.position;
        for (i, (kind, _, _, _)) in entity_models::MOBS.iter().enumerate() {
            let x = (i % 7) as i32 * 6 - 18;
            let z = (i / 7) as i32 * 7 + 3;
            let mut y = 80;
            while self.world.get(x, y, z) == 0 && y > 0 {
                y -= 1;
            }
            let mut e = Entity::new(
                i as i32 + 1000,
                Kind::Mob(*kind),
                glam::IVec3::new(x * 32, (y + 1) * 32, z * 32),
                180.,
                0.,
            );
            e.fields.insert(
                16,
                mcrust::entity::Metadata::Byte(if *kind == 55 || *kind == 62 { 2 } else { 0 }),
            );
            self.entities.entries.insert(e.id, e);
        }
        self.entities.entries.insert(
            999,
            Entity::new(
                999,
                Kind::Player([0; 16]),
                glam::IVec3::new(0, 64 * 32, 0),
                180.,
                0.,
            ),
        );
    }
    fn poll(&mut self) {
        if let Some(rx) = &self.auth_rx {
            let messages = rx.try_iter().collect::<Vec<_>>();
            for message in messages {
                match message {
                    AuthMessage::Progress(s) => self.status = s,
                    AuthMessage::Done(result) => {
                        self.auth_rx = None;
                        match result {
                            Ok(session) => {
                                if self.session.as_ref().map(|s| &s.uuid) != Some(&session.uuid) {
                                    self.disconnect_game();
                                }
                                self.status = format!("Signed in as {}", session.name);
                                if let Some(account) =
                                    self.accounts.iter_mut().find(|a| a.uuid == session.uuid)
                                {
                                    *account = session.clone();
                                } else {
                                    self.accounts.push(session.clone());
                                }
                                self.session = Some(session);
                                if self.persist_settings && !self.account_store_loaded {
                                    self.status = "Signed in for this run; unreadable saved-account file preserved".into();
                                } else if self.persist_settings {
                                    if let Err(e) = mcrust::account_store::save(
                                        std::path::Path::new("accounts.local.json"),
                                        &self.accounts,
                                    ) {
                                        self.status =
                                            format!("Account signed in; could not save it: {e}");
                                    }
                                }
                                if self.auto_join {
                                    self.auto_join = false;
                                    self.connect();
                                }
                            }
                            Err(e) => {
                                self.status = format!("{e:#}");
                                self.auto_join = false;
                            }
                        }
                    }
                }
            }
        }
        if let Some(connection) = &self.connection {
            let messages = connection.rx.try_iter().take(256).collect::<Vec<_>>();
            for message in messages {
                match message {
                    NetEvent::Status(s) => self.status = s,
                    NetEvent::Login { uuid, name } => {
                        self.own_uuid = mcrust::skin::uuid(&uuid).unwrap_or([0; 16]);
                        self.status = format!("Logged in as {name} ({uuid}); waiting for world…")
                    }
                    NetEvent::Disconnected(reason) => {
                        self.status = reason;
                        self.connection = None;
                        self.menu = true;
                        self.screen = menus::Screen::Disconnected;
                        self.player.ready = false;
                        self.keys.clear();
                    }
                    NetEvent::Packet(packet) => {
                        if let Err(e) = self.packet(&packet) {
                            self.status = format!("Invalid server packet: {e:#}");
                            self.connection = None;
                            self.menu = true;
                            self.player.ready = false;
                        }
                    }
                }
            }
        }
    }
    fn packet(&mut self, packet: &[u8]) -> Result<()> {
        let mut r = Reader::new(packet);
        let id = r.varint()?;
        *self.packets.entry(id).or_default() += 1;
        if self.entities.handle(packet)? {
            return Ok(());
        }
        match id {
            0x01 => {
                self.entity_id = r.i32()?;
                self.gamemode = r.u8()? & 7;
                self.world.dimension = r.u8()? as i8 as i32;
            }
            0x02 => {
                let text = network::chat_text(&r.string(32767)?);
                self.chat.push_back(text);
                while self.chat.len() > 100 {
                    self.chat.pop_front();
                }
            }
            0x06 => {
                self.health = r.f32()?;
                self.food = r.varint()?;
            }
            0x07 => {
                let dim = r.i32()?;
                if dim != self.world.dimension {
                    self.world = World::default();
                    self.world.dimension = dim;
                    self.renderer.clear();
                    self.entities = Default::default();
                }
                let _difficulty = r.u8()?;
                self.gamemode = r.u8()?;
                self.player.ready = false;
            }
            0x08 => {
                let pos = [r.f64()?, r.f64()?, r.f64()?];
                let yaw = r.f32()?;
                let pitch = r.f32()?;
                let flags = r.u8()?;
                anyhow::ensure!(
                    pos.iter().all(|n| n.is_finite() && n.abs() < 3.2e7)
                        && yaw.is_finite()
                        && pitch.is_finite(),
                    "non-finite server position"
                );
                for (i, n) in pos.into_iter().enumerate() {
                    if flags & (1 << i) != 0 {
                        self.player.position[i] += n;
                    } else {
                        self.player.position[i] = n;
                        self.player.velocity[i] = 0.;
                    }
                }
                self.player.yaw = if flags & 8 != 0 {
                    self.player.yaw + yaw
                } else {
                    yaw
                };
                self.player.pitch = if flags & 16 != 0 {
                    self.player.pitch + pitch
                } else {
                    pitch
                };
                self.player.ready = true;
                self.previous_position = self.player.position;
                self.send(network::movement(
                    self.player.position.to_array(),
                    self.player.yaw,
                    self.player.pitch,
                    false,
                ));
                self.menu = false;
                self.status = "Connected".into();
            }
            0x09 => {
                self.selected = (r.u8()? as usize).min(8);
            }
            0x12 => {
                let entity = r.varint()?;
                if entity == self.entity_id {
                    self.player.velocity = glam::DVec3::new(
                        r.i16()? as f64 / 8000.,
                        r.i16()? as f64 / 8000.,
                        r.i16()? as f64 / 8000.,
                    );
                }
            }
            0x1d => {
                let entity = r.varint()?;
                let effect = r.u8()?;
                let amplifier = r.u8()?;
                let _duration = r.varint()?;
                let _flags = r.u8()?;
                if entity == self.entity_id && effect == 8 {
                    self.player.jump_boost = Some(amplifier);
                }
            }
            0x1e => {
                let entity = r.varint()?;
                let effect = r.u8()?;
                if entity == self.entity_id && effect == 8 {
                    self.player.jump_boost = None;
                }
            }
            0x20 => {
                let (entity, attributes) = mcrust::attributes::read(&mut r)?;
                if entity == self.entity_id {
                    for attr in attributes {
                        if attr.name == "generic.movementSpeed" {
                            self.player.walk_speed = attr.value(true).clamp(0.0, 1024.0);
                        }
                    }
                }
            }
            0x21 => {
                let x = r.i32()?;
                let z = r.i32()?;
                let full = r.bool()?;
                let mask = r.u16()?;
                let data = r.bytes(p::MAX_INFLATED)?;
                self.world
                    .apply_chunk(x, z, mask, full, self.world.dimension == 0, data)?;
            }
            0x22 => {
                let cx = r.i32()?;
                let cz = r.i32()?;
                let count = r.count(65536)?;
                for _ in 0..count {
                    let packed = r.u16()?;
                    let state = r.varint()?;
                    anyhow::ensure!((0..65536).contains(&state), "invalid block state");
                    self.world.set(
                        cx * 16 + (packed >> 12) as i32,
                        (packed & 255) as i32,
                        cz * 16 + ((packed >> 8) & 15) as i32,
                        state as u16,
                    );
                }
            }
            0x23 => {
                let [x, y, z] = r.position()?;
                let state = r.varint()?;
                anyhow::ensure!((0..65536).contains(&state), "invalid block state");
                self.world.set(x, y, z, state as u16);
            }
            0x26 => {
                let sky = r.bool()?;
                let count = r.count(1024)?;
                let mut chunks = Vec::with_capacity(count);
                for _ in 0..count {
                    chunks.push((r.i32()?, r.i32()?, r.u16()?));
                }
                for (x, z, mask) in chunks {
                    let size = mask.count_ones() as usize
                        * (8192 + 2048 + if sky { 2048 } else { 0 })
                        + 256;
                    self.world
                        .apply_chunk(x, z, mask, true, sky, r.take(size)?)?;
                }
            }
            0x2b => {
                let reason = r.u8()?;
                let value = r.f32()?;
                if reason == 3 {
                    self.gamemode = value as u8;
                }
            }
            0x2f => {
                let window = r.u8()? as i8;
                let index = r.i16()?;
                let slot = Slot::read(&mut r)?;
                if window == 0 && (36..45).contains(&index) {
                    self.hotbar[index as usize - 36] = slot;
                }
            }
            0x30 => {
                let window = r.u8()?;
                let n = r.i16()?;
                anyhow::ensure!((0..=4096).contains(&n), "invalid inventory length");
                for i in 0..n {
                    let slot = Slot::read(&mut r)?;
                    if window == 0 && (36..45).contains(&i) {
                        self.hotbar[i as usize - 36] = slot;
                    }
                }
            }
            0x39 => {
                let flags = r.u8()?;
                self.player.can_fly = flags & 4 != 0;
                self.player.flying = flags & 2 != 0;
                let fly = r.f32()?;
                let walk = r.f32()?;
                anyhow::ensure!(
                    fly.is_finite()
                        && walk.is_finite()
                        && (0.0..=1.0).contains(&fly)
                        && (0.0..=1.0).contains(&walk),
                    "invalid player abilities speeds"
                );
                self.player.fly_speed = fly as f64;
                self.player.ability_walk_speed = walk;
            }
            _ => {}
        }
        Ok(())
    }
    fn send(&self, p: Vec<u8>) {
        if let Some(c) = &self.connection {
            c.send(p);
        }
    }
    fn select(&mut self, index: usize) {
        self.selected = index % 9;
        let mut p = vec![9];
        p.extend((self.selected as i16).to_be_bytes());
        self.send(p);
    }
    fn toggle_flight(&mut self) {
        if self.player.can_fly {
            self.player.flying = !self.player.flying;
            let mut packet = vec![0x13, if self.player.flying { 2 } else { 0 }];
            packet.extend((self.player.fly_speed as f32).to_be_bytes());
            packet.extend(self.player.ability_walk_speed.to_be_bytes());
            self.send(packet);
        }
    }
    fn ray(&self) -> Option<BlockHit> {
        let start = self.player.eye();
        let dir = self.player.direction();
        let mut previous = start.floor().as_ivec3().to_array();
        for i in 1..=225 {
            let point = start + dir * (i as f64 * 0.02);
            let p = point.floor().as_ivec3().to_array();
            if p == previous {
                continue;
            }
            if self.world.get(p[0], p[1], p[2]) >> 4 != 0 {
                let diff = [previous[0] - p[0], previous[1] - p[1], previous[2] - p[2]];
                let face = match diff {
                    [0, -1, 0] => 0,
                    [0, 1, 0] => 1,
                    [0, 0, -1] => 2,
                    [0, 0, 1] => 3,
                    [-1, 0, 0] => 4,
                    _ => 5,
                };
                return Some(BlockHit {
                    target: p,
                    adjacent: previous,
                    face,
                    hit: (point - point.floor()).as_vec3().to_array(),
                });
            }
            previous = p;
        }
        None
    }
    fn held_stack(&self) -> Option<(u16, u16)> {
        self.hotbar[self.selected]
            .as_ref()
            .map(|s| (s.id as u16, s.damage))
            .or_else(|| self.sandbox.then_some((SANDBOX_ITEMS[self.selected], 0)))
    }
    fn click(&mut self, button: MouseButton) {
        if button == MouseButton::Left {
            self.hand_swing = 6;
            self.send(vec![0x0a]);
        }
        let Some(BlockHit {
            target,
            adjacent,
            face,
            hit,
        }) = self.ray()
        else {
            return;
        };
        if button == MouseButton::Left {
            if self.sandbox {
                self.world.set(target[0], target[1], target[2], 0);
            } else if self.gamemode == 1 {
                let mut p = vec![7, 0];
                p::position(target, &mut p);
                p.push(face);
                self.send(p);
                self.send(vec![0x0a]);
            } else {
                self.status = "Survival digging and tool behavior are not ported yet".into();
            }
        } else if button == MouseButton::Right {
            if self.sandbox {
                let item = SANDBOX_ITEMS[self.selected];
                if item < 256 {
                    self.world
                        .set(adjacent[0], adjacent[1], adjacent[2], item << 4);
                }
            } else {
                let mut p = vec![8];
                p::position(target, &mut p);
                p.push(face);
                if let Some(slot) = &self.hotbar[self.selected] {
                    slot.write(&mut p);
                } else {
                    p.extend((-1i16).to_be_bytes());
                }
                p.extend(hit.map(|n| (n.clamp(0., 1.) * 16.) as u8));
                self.send(p);
            }
        }
    }
    fn tick(&mut self) {
        self.poll();
        for upload in self.skins.poll(&self.entities.profiles) {
            self.renderer.upload_skin(&upload);
        }
        let now = Instant::now();
        let delta = now.duration_since(self.last_frame).as_secs_f32();
        self.last_frame = now;
        if delta > 0. {
            self.fps = self.fps * 0.9 + 0.1 / delta;
        }
        if now.duration_since(self.last_tick) > Duration::from_millis(500) {
            self.last_tick = now - Duration::from_millis(50);
        }
        while now.duration_since(self.last_tick) >= Duration::from_millis(50) {
            self.last_tick += Duration::from_millis(50);
            self.hand_swing = self.hand_swing.saturating_sub(1);
            self.previous_equip_progress = self.equip_progress;
            let held = self.held_stack();
            let target = if held == self.equipped_item { 1.0 } else { 0.0 };
            self.equip_progress += (target - self.equip_progress).clamp(-0.4, 0.4);
            if self.equip_progress < 0.1 {
                self.equipped_item = held;
            }
            if !self.menu || !self.sandbox {
                self.entities.tick();
            }
            let mut input = if self.menu || self.chat_open || !self.grabbed {
                Input::default()
            } else {
                Input {
                    forward: self.keys.contains(&KeyCode::KeyW) as u8 as f64
                        - self.keys.contains(&KeyCode::KeyS) as u8 as f64,
                    strafe: self.keys.contains(&KeyCode::KeyA) as u8 as f64
                        - self.keys.contains(&KeyCode::KeyD) as u8 as f64,
                    jump: self.keys.contains(&KeyCode::Space),
                    sneak: self.keys.contains(&KeyCode::ShiftLeft),
                    sprint: self.keys.contains(&KeyCode::ControlLeft),
                }
            };
            input.sprint = input.sprint
                && input.forward >= 0.8
                && !input.sneak
                && (self.food > 6 || self.player.can_fly);
            if !self.menu || !self.sandbox {
                if self.player.ready {
                    if input.sprint != self.was_sprinting {
                        self.send(network::entity_action(
                            self.entity_id,
                            if input.sprint { 3 } else { 4 },
                        ));
                        self.was_sprinting = input.sprint;
                    }
                    if input.sneak != self.was_sneaking {
                        self.send(network::entity_action(
                            self.entity_id,
                            if input.sneak { 0 } else { 1 },
                        ));
                        self.was_sneaking = input.sneak;
                    }
                }
                self.previous_position = self.player.position;
                self.player.tick(&self.world, input);
                if self.player.ready {
                    let packet = self.movement.packet(
                        self.player.position.to_array(),
                        self.player.yaw,
                        self.player.pitch,
                        self.player.on_ground,
                    );
                    self.send(packet);
                }
            }
            if self.sandbox && self.player.position.y < 0.0 {
                self.player.position.y = 68.;
                self.player.velocity = glam::DVec3::ZERO;
                self.previous_position = self.player.position;
            }
        }
        self.render_player = self.player.clone();
        let alpha = now.duration_since(self.last_tick).as_secs_f64() / 0.05;
        self.render_player.position = self
            .previous_position
            .lerp(self.player.position, alpha.clamp(0.0, 1.0));
        self.renderer
            .prepare(&mut self.world, &self.assets, &self.render_player);
        let held = self.equipped_item;
        self.renderer.prepare_entities(
            &self.assets,
            &self.models,
            &self.entities,
            &renderer::SceneView {
                alpha: alpha as f32,
                yaw: self.player.yaw,
                hand: !self.menu && self.player.ready && self.gamemode != 3,
                swing: if self.hand_swing == 0 {
                    0.
                } else {
                    1. - (self.hand_swing as f32 - alpha as f32) / 6.
                },
                held,
                equip: 1.0
                    - (self.previous_equip_progress
                        + (self.equip_progress - self.previous_equip_progress) * alpha as f32),
                skin: self.skins.get(self.own_uuid),
                skins: &self.skins,
            },
        );
    }
    fn draw_menu(&mut self, ctx: &egui::Context) -> Option<MenuAction> {
        use menus::Screen::*;
        let c = self.menus.canvas(ctx);
        let w = c.size.x;
        let h = c.size.y;
        let white = egui::Color32::WHITE;
        let mut action = None;
        c.background(self.screen == Main, self.screen == Pause);
        match self.screen {
            Main => {
                c.logo();
                let y = h / 4.0 + 48.0;
                if c.button("singleplayer", "Singleplayer", w / 2. - 100., y, 200., true) {
                    action = Some(MenuAction::Open(Singleplayer));
                }
                if c.button(
                    "multiplayer",
                    "Multiplayer",
                    w / 2. - 100.,
                    y + 24.,
                    200.,
                    true,
                ) {
                    action = Some(MenuAction::Open(Multiplayer));
                }
                c.button(
                    "realms",
                    "Minecraft Realms",
                    w / 2. - 100.,
                    y + 48.,
                    200.,
                    false,
                );
                if c.button("options", "Options...", w / 2. - 100., y + 84., 98., true) {
                    action = Some(MenuAction::Open(Options));
                }
                if c.button("quit", "Quit Game", w / 2. + 2., y + 84., 98., true) {
                    action = Some(MenuAction::Quit);
                }
                if c.button("accounts", "Accounts", w - 85., 5., 80., true) {
                    action = Some(MenuAction::Open(Accounts));
                }
                c.text("Minecraft 1.8.9", 2., h - 10., white, true);
                let copyright = "Copyright Mojang AB. Do not distribute!";
                c.text(
                    copyright,
                    w - c.text_width(copyright) - 2.,
                    h - 10.,
                    white,
                    true,
                );
                c.text(
                    "Rust port - development",
                    2.,
                    2.,
                    egui::Color32::from_gray(224),
                    true,
                );
            }
            Pause => {
                c.centered("Game menu", 40., white);
                let y = h / 4. + 8.;
                if c.button("resume", "Back to Game", w / 2. - 100., y + 24., 200., true) {
                    action = Some(MenuAction::Resume);
                }
                if c.button(
                    "pause-options",
                    "Options...",
                    w / 2. - 100.,
                    y + 72.,
                    98.,
                    true,
                ) {
                    action = Some(MenuAction::Open(Options));
                }
                if c.button(
                    "pause-accounts",
                    "Accounts",
                    w / 2. + 2.,
                    y + 72.,
                    98.,
                    true,
                ) {
                    action = Some(MenuAction::Open(Accounts));
                }
                if c.button(
                    "disconnect",
                    "Disconnect",
                    w / 2. - 100.,
                    y + 120.,
                    200.,
                    true,
                ) {
                    action = Some(MenuAction::Disconnect);
                }
            }
            Multiplayer => {
                c.centered("Play Multiplayer", 20., white);
                c.text(
                    "Server Address",
                    w / 2. - 100.,
                    55.,
                    egui::Color32::from_gray(160),
                    true,
                );
                c.input(
                    "server-address",
                    w / 2. - 100.,
                    70.,
                    200.,
                    &mut self.config.server,
                );
                let name = self
                    .session
                    .as_ref()
                    .map(|s| s.name.as_str())
                    .unwrap_or(&self.config.username);
                c.centered(&format!("Playing as {name}"), 105., white);
                if c.button("join", "Join Server", w / 2. - 100., h - 72., 200., true) {
                    action = Some(MenuAction::Connect);
                }
                if c.button(
                    "server-accounts",
                    "Accounts",
                    w / 2. - 100.,
                    h - 48.,
                    98.,
                    true,
                ) {
                    action = Some(MenuAction::Open(Accounts));
                }
                if c.button("server-cancel", "Cancel", w / 2. + 2., h - 48., 98., true) {
                    action = Some(MenuAction::Open(Main));
                }
            }
            Singleplayer => {
                c.centered("Select World", 20., white);
                c.centered("Local sandbox (test world)", 65., white);
                c.centered(
                    "Vanilla saves and world generation are not ported yet.",
                    82.,
                    egui::Color32::from_gray(160),
                );
                if c.button(
                    "sandbox",
                    "Play Selected World",
                    w / 2. - 100.,
                    h - 72.,
                    200.,
                    true,
                ) {
                    action = Some(MenuAction::Sandbox);
                }
                if c.button("world-cancel", "Cancel", w / 2. - 100., h - 48., 200., true) {
                    action = Some(MenuAction::Open(Main));
                }
            }
            Options => {
                c.centered("Options", 20., white);
                let mut fov = (self.renderer.fov - 30.) / 80.;
                let label = if self.renderer.fov == 70. {
                    "FOV: Normal".to_owned()
                } else {
                    format!("FOV: {:.0}", self.renderer.fov)
                };
                if c.slider("fov", &label, w / 2. - 155., 52., 150., &mut fov) {
                    self.renderer.fov = 30. + fov * 80.;
                }
                c.button(
                    "difficulty",
                    "Difficulty: Normal",
                    w / 2. + 5.,
                    52.,
                    150.,
                    false,
                );
                if c.button(
                    "video",
                    "Video Settings...",
                    w / 2. - 155.,
                    100.,
                    150.,
                    true,
                ) {
                    action = Some(MenuAction::Open(Video));
                }
                if c.button("controls", "Controls...", w / 2. + 5., 100., 150., true) {
                    action = Some(MenuAction::Open(Controls));
                }
                if c.button(
                    "option-accounts",
                    "Accounts...",
                    w / 2. - 155.,
                    124.,
                    150.,
                    true,
                ) {
                    action = Some(MenuAction::Open(Accounts));
                }
                c.button(
                    "sounds",
                    "Music & Sounds...",
                    w / 2. + 5.,
                    124.,
                    150.,
                    false,
                );
                if c.button("options-done", "Done", w / 2. - 100., h - 28., 200., true) {
                    action = Some(MenuAction::Done);
                }
            }
            Controls => {
                c.centered("Controls", 20., white);
                let label = format!("Sensitivity: {:.0}%", self.config.sensitivity * 200.);
                c.slider(
                    "sensitivity",
                    &label,
                    w / 2. - 155.,
                    45.,
                    150.,
                    &mut self.config.sensitivity,
                );
                if c.button(
                    "invert",
                    if self.config.invert_mouse {
                        "Invert Mouse: ON"
                    } else {
                        "Invert Mouse: OFF"
                    },
                    w / 2. + 5.,
                    45.,
                    150.,
                    true,
                ) {
                    self.config.invert_mouse = !self.config.invert_mouse;
                }
                for (i, (key, name)) in [
                    ("W", "Forward"),
                    ("S", "Back"),
                    ("A", "Left"),
                    ("D", "Right"),
                    ("Space", "Jump"),
                    ("Left Shift", "Sneak"),
                    ("Left Ctrl", "Sprint"),
                ]
                .iter()
                .enumerate()
                {
                    let y = 77. + i as f32 * 18.;
                    c.text(name, w / 2. - 150., y, white, true);
                    c.text(key, w / 2. + 35., y, white, true);
                }
                if c.button("controls-done", "Done", w / 2. - 100., h - 28., 200., true) {
                    action = Some(MenuAction::Open(Options));
                }
            }
            Video => {
                c.centered("Video Settings", 20., white);
                let mut distance = (self.renderer.distance as f32 - 2.) / 14.;
                let label = format!("Render Distance: {} chunks", self.renderer.distance);
                if c.slider(
                    "render-distance",
                    &label,
                    w / 2. - 155.,
                    45.,
                    150.,
                    &mut distance,
                ) {
                    self.renderer.distance = (2. + distance * 14.).round() as i32;
                }
                let mut saturation = self.renderer.saturation / 2.;
                let label = format!("Saturation: {:.0}%", self.renderer.saturation * 100.);
                if c.slider(
                    "saturation",
                    &label,
                    w / 2. + 5.,
                    45.,
                    150.,
                    &mut saturation,
                ) {
                    self.renderer.saturation = saturation * 2.;
                }
                c.button(
                    "graphics",
                    "Graphics: Fancy",
                    w / 2. - 155.,
                    69.,
                    150.,
                    false,
                );
                c.button("api", "Renderer: Vulkan", w / 2. + 5., 69., 150., false);
                if c.button("video-done", "Done", w / 2. - 100., h - 28., 200., true) {
                    action = Some(MenuAction::Open(Options));
                }
            }
            Accounts => {
                let scroll = ctx.input(|i| i.raw_scroll_delta.y);
                let max = self.accounts.len().saturating_sub(3);
                if scroll < 0.0 {
                    self.account_scroll = (self.account_scroll + 1).min(max);
                } else if scroll > 0.0 {
                    self.account_scroll = self.account_scroll.saturating_sub(1);
                }
                self.account_scroll = self.account_scroll.min(max);
                c.centered("In-Game Account Switcher", 15., white);
                let name = self
                    .session
                    .as_ref()
                    .map(|s| s.name.as_str())
                    .unwrap_or(&self.config.username);
                c.centered(
                    &format!("Current account: {name}"),
                    32.,
                    egui::Color32::from_gray(160),
                );
                for (i, account) in self
                    .accounts
                    .iter()
                    .enumerate()
                    .skip(self.account_scroll)
                    .take(3)
                {
                    if c.button(
                        &format!("account-{i}"),
                        &account.name,
                        w / 2. - 100.,
                        48. + (i - self.account_scroll) as f32 * 22.,
                        200.,
                        true,
                    ) {
                        action = Some(MenuAction::SelectAccount(i));
                    }
                }
                let y = h - 115.;
                c.text("Offline name", w / 2. - 155., y - 10., white, true);
                c.input(
                    "offline-name",
                    w / 2. - 155.,
                    y,
                    150.,
                    &mut self.config.username,
                );
                if c.button("use-offline", "Use Offline", w / 2. + 5., y, 150., true) {
                    action = Some(MenuAction::Offline);
                }
                c.input(
                    "client-id",
                    w / 2. - 155.,
                    y + 25.,
                    150.,
                    &mut self.config.client_id,
                );
                if c.button(
                    "microsoft",
                    "Microsoft Login",
                    w / 2. + 5.,
                    y + 25.,
                    150.,
                    self.auth_rx.is_none(),
                ) {
                    action = Some(MenuAction::Login);
                }
                c.text(
                    "Application ID (optional for IAS browser login)",
                    w / 2. - 155.,
                    y + 47.,
                    egui::Color32::from_gray(160),
                    true,
                );
                let status = self.status.chars().take(64).collect::<String>();
                c.centered(&status, h - 45., white);
                if c.button("account-back", "Done", w / 2. - 100., h - 25., 98., true) {
                    action = Some(MenuAction::Done);
                }
                if c.button(
                    "sign-out",
                    if self.auth_rx.is_some() {
                        "Cancel Login"
                    } else {
                        "Sign out"
                    },
                    w / 2. + 2.,
                    h - 25.,
                    98.,
                    true,
                ) {
                    action = Some(if self.auth_rx.is_some() {
                        MenuAction::CancelAuth
                    } else {
                        MenuAction::SignOut
                    });
                }
            }
            Connecting | Disconnected => {
                c.centered(
                    if self.screen == Connecting {
                        "Connecting to the server..."
                    } else {
                        "Disconnected"
                    },
                    h / 2. - 45.,
                    white,
                );
                for (i, line) in self.status.as_bytes().chunks(60).take(4).enumerate() {
                    c.centered(
                        &String::from_utf8_lossy(line),
                        h / 2. - 20. + i as f32 * 11.,
                        white,
                    );
                }
                if c.button(
                    "connection-cancel",
                    if self.screen == Connecting {
                        "Cancel"
                    } else {
                        "Back to server list"
                    },
                    w / 2. - 100.,
                    h / 2. + 45.,
                    200.,
                    true,
                ) {
                    action = Some(MenuAction::Disconnect);
                }
            }
        }
        action
    }
    fn menu_action(&mut self, action: MenuAction) {
        use MenuAction::*;
        match action {
            Open(screen) => {
                if matches!(screen, menus::Screen::Options | menus::Screen::Accounts)
                    && matches!(
                        self.screen,
                        menus::Screen::Main | menus::Screen::Pause | menus::Screen::Multiplayer
                    )
                {
                    self.menu_parent = self.screen;
                }
                self.screen = screen;
                if matches!(screen, menus::Screen::Options | menus::Screen::Main) {
                    self.save_config();
                }
            }
            Resume => self.menu = false,
            Sandbox => self.sandbox(),
            Connect => {
                self.save_config();
                self.connect();
            }
            Disconnect => {
                self.disconnect_game();
                self.screen = menus::Screen::Main;
                self.menu = true;
            }
            Quit => self.quit = true,
            Login => {
                self.save_config();
                self.start_auth();
            }
            SelectAccount(index) => self.select_account(index),
            Offline => {
                self.auth_cancel.store(true, Ordering::Relaxed);
                self.auth_rx = None;
                self.auto_join = false;
                self.disconnect_game();
                self.session = None;
                self.status = format!("Offline account: {}", self.config.username);
                self.save_config();
            }
            SignOut => {
                self.disconnect_game();
                if let Some(active) = &self.session {
                    self.accounts.retain(|a| a.uuid != active.uuid);
                }
                self.session = None;
                self.status = "Signed out".into();
                if self.persist_settings && self.account_store_loaded {
                    if let Err(e) = mcrust::account_store::save(
                        std::path::Path::new("accounts.local.json"),
                        &self.accounts,
                    ) {
                        self.status =
                            format!("Signed out of this run; could not update saved accounts: {e}");
                    }
                } else if self.persist_settings {
                    self.status =
                        "Signed out of this run; unreadable saved-account file preserved".into();
                }
            }
            CancelAuth => {
                self.auth_cancel.store(true, Ordering::Relaxed);
                self.auto_join = false;
                self.status = "Canceling sign-in...".into();
            }
            Done => {
                self.save_config();
                self.screen = self.menu_parent;
            }
        }
    }
    fn ui(&mut self, ctx: &egui::Context) {
        if self.menu {
            let action = self.draw_menu(ctx);
            if let Some(action) = action {
                self.menu_action(action);
            }
        } else {
            let slots = std::array::from_fn(|i| {
                self.hotbar[i]
                    .as_ref()
                    .map(|s| (s.id as u16, s.damage, s.count))
                    .or_else(|| self.sandbox.then_some((SANDBOX_ITEMS[i], 0, 1)))
            });
            self.hud.draw(
                ctx,
                &self.assets,
                self.renderer.atlas_id,
                &hud::Hotbar {
                    selected: self.selected,
                    health: self.health,
                    food: self.food,
                    survival: self.gamemode != 1,
                    slots,
                },
            );
            egui::Area::new("health".into())
                .anchor(egui::Align2::CENTER_BOTTOM, [0., -85.])
                .show(ctx, |ui| {
                    if self.sandbox {
                        ui.label(
                            egui::RichText::new("Local sandbox")
                                .color(egui::Color32::WHITE)
                                .background_color(egui::Color32::from_black_alpha(150)),
                        );
                    }
                    if self.health <= 0. && ui.button("Respawn").clicked() {
                        self.send(vec![0x16, 0]);
                    }
                });
            if self.debug {
                egui::Window::new("Debug")
                    .anchor(egui::Align2::LEFT_TOP, [8., 8.])
                    .collapsible(false)
                    .show(ctx, |ui| {
                        ui.label(format!(
                            "{:.0} FPS · Vulkan / {}",
                            self.fps, self.renderer.adapter_name
                        ));
                        ui.label(format!(
                            "XYZ {:.3} / {:.3} / {:.3}",
                            self.player.position.x, self.player.position.y, self.player.position.z
                        ));
                        ui.label(format!(
                            "{} chunks · {} pending meshes",
                            self.world.chunks.len(),
                            self.world.dirty.len()
                        ));
                        ui.label(format!(
                            "Yaw {:.1} Pitch {:.1} Ground {}",
                            self.player.yaw, self.player.pitch, self.player.on_ground
                        ));
                        ui.label(&self.status);
                    });
            }
            egui::Area::new("chat".into())
                .anchor(egui::Align2::LEFT_BOTTOM, [12., -90.])
                .show(ctx, |ui| {
                    for line in self
                        .chat
                        .iter()
                        .rev()
                        .take(if self.chat_open { 15 } else { 5 })
                        .collect::<Vec<_>>()
                        .into_iter()
                        .rev()
                    {
                        ui.label(
                            egui::RichText::new(line)
                                .color(egui::Color32::WHITE)
                                .background_color(egui::Color32::from_black_alpha(150)),
                        );
                    }
                    if self.chat_open {
                        let response = ui.add(
                            egui::TextEdit::singleline(&mut self.chat_input)
                                .desired_width(600.)
                                .char_limit(100),
                        );
                        response.request_focus();
                        if ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                            if !self.chat_input.is_empty() {
                                self.send(network::chat(&self.chat_input));
                                if self.sandbox {
                                    self.chat.push_back(format!(
                                        "<{}> {}",
                                        self.config.username, self.chat_input
                                    ));
                                }
                            }
                            self.chat_input.clear();
                            self.chat_open = false;
                        }
                    }
                });
        }
    }
}
impl Drop for Game {
    fn drop(&mut self) {
        self.auth_cancel.store(true, Ordering::Relaxed);
        self.save_config();
    }
}

fn main() -> Result<()> {
    let mut args = Args::parse();
    if args.assets == std::path::Path::new("assets") && !args.assets.is_dir() {
        if let Some(parent) = std::env::current_exe()?.parent() {
            let nearby = parent.join("assets");
            if nearby.is_dir() {
                args.assets = nearby;
            }
        }
    }
    if let Some(server) = &args.ping {
        println!(
            "{}",
            serde_json::to_string_pretty(&network::ping(&Address::parse(server)?)?)?
        );
        return Ok(());
    }
    if args.check_vulkan {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends: wgpu::Backends::VULKAN,
            ..Default::default()
        });
        let adapters = instance.enumerate_adapters(wgpu::Backends::VULKAN);
        anyhow::ensure!(!adapters.is_empty(), "No Vulkan adapters available");
        for adapter in adapters {
            let info = adapter.get_info();
            println!("Vulkan: {} ({:?})", info.name, info.device_type);
        }
        return Ok(());
    }
    anyhow::ensure!(
        args.screenshot.is_none() || args.frames.is_some(),
        "--screenshot requires --frames"
    );
    anyhow::ensure!(args.frames != Some(0), "--frames must be positive");
    let event_loop = EventLoop::new()?;
    let window = Arc::new(
        WindowBuilder::new()
            .with_title("Mcrust — Minecraft 1.8.9 Rust/Vulkan port (development)")
            .with_inner_size(winit::dpi::LogicalSize::new(1280., 720.))
            .build(&event_loop)?,
    );
    let mut game = Game::new(window.clone(), &args)?;
    let render_error = std::rc::Rc::new(std::cell::RefCell::new(None));
    let loop_error = render_error.clone();
    event_loop
        .run(move |event, target| {
            target.set_control_flow(ControlFlow::Poll);
            match event {
                Event::WindowEvent { window_id, event } if window_id == window.id() => {
                    let response = game.gui_state.on_window_event(&window, &event);
                    match event {
                        WindowEvent::CloseRequested => target.exit(),
                        WindowEvent::Resized(size) => game.renderer.resize(size),
                        WindowEvent::Focused(false) => {
                            game.keys.clear();
                            if args.frames.is_none() {
                                game.menu = true;
                            }
                        }
                        WindowEvent::KeyboardInput { event, .. } if args.frames.is_none() => {
                            if let PhysicalKey::Code(key) = event.physical_key {
                                if event.state == ElementState::Released {
                                    game.keys.remove(&key);
                                } else if !event.repeat {
                                    if key == KeyCode::Escape {
                                        if game.chat_open {
                                            game.chat_open = false;
                                        } else {
                                            if !game.menu {
                                                game.menu = true;
                                                game.screen = menus::Screen::Pause;
                                            } else {
                                                game.screen = match game.screen {
                                                    menus::Screen::Controls
                                                    | menus::Screen::Video => {
                                                        menus::Screen::Options
                                                    }
                                                    menus::Screen::Pause => {
                                                        game.menu = false;
                                                        menus::Screen::Pause
                                                    }
                                                    menus::Screen::Main => menus::Screen::Main,
                                                    _ => {
                                                        if game.connection.is_some() {
                                                            menus::Screen::Pause
                                                        } else {
                                                            menus::Screen::Main
                                                        }
                                                    }
                                                };
                                            }
                                        }
                                        game.keys.clear();
                                    } else if !response.consumed && !game.menu && !game.chat_open {
                                        game.keys.insert(key);
                                        match key {
                                            KeyCode::KeyT => {
                                                game.chat_open = true;
                                                game.keys.clear();
                                            }
                                            KeyCode::F3 => game.debug = !game.debug,
                                            KeyCode::KeyF => game.toggle_flight(),
                                            KeyCode::Digit1 => game.select(0),
                                            KeyCode::Digit2 => game.select(1),
                                            KeyCode::Digit3 => game.select(2),
                                            KeyCode::Digit4 => game.select(3),
                                            KeyCode::Digit5 => game.select(4),
                                            KeyCode::Digit6 => game.select(5),
                                            KeyCode::Digit7 => game.select(6),
                                            KeyCode::Digit8 => game.select(7),
                                            KeyCode::Digit9 => game.select(8),
                                            _ => {}
                                        }
                                    }
                                }
                            }
                        }
                        WindowEvent::MouseInput {
                            state: ElementState::Pressed,
                            button,
                            ..
                        } if !response.consumed
                            && !game.menu
                            && !game.chat_open
                            && game.grabbed =>
                        {
                            game.click(button)
                        }
                        WindowEvent::MouseWheel { delta, .. }
                            if args.frames.is_none() && !game.menu && !game.chat_open =>
                        {
                            let y = match delta {
                                MouseScrollDelta::LineDelta(_, y) => y,
                                MouseScrollDelta::PixelDelta(p) => p.y as f32,
                            };
                            let index = (game.selected as i32 - if y > 0. { 1 } else { -1 })
                                .rem_euclid(9) as usize;
                            game.select(index);
                        }
                        WindowEvent::RedrawRequested => {
                            game.tick();
                            let ctx = game.gui.clone();
                            let input = game.gui_state.take_egui_input(&window);
                            let output = ctx.run(input, |ctx| game.ui(ctx));
                            if game.quit {
                                target.exit();
                            }
                            game.gui_state
                                .handle_platform_output(&window, output.platform_output);
                            let paint = ctx.tessellate(output.shapes, output.pixels_per_point);
                            let last = args.frames.is_some_and(|n| game.frames + 1 >= n);
                            match game.renderer.render(
                                &paint,
                                &output.textures_delta,
                                output.pixels_per_point,
                                &game.render_player,
                                if last {
                                    args.screenshot.as_deref()
                                } else {
                                    None
                                },
                            ) {
                                Ok(true) => {
                                    game.frames += 1;
                                    if last {
                                        target.exit();
                                    }
                                }
                                Ok(false) => {}
                                Err(e) => {
                                    *loop_error.borrow_mut() = Some(e);
                                    target.exit();
                                }
                            }
                        }
                        _ => {}
                    }
                    let grab = args.frames.is_none()
                        && !game.menu
                        && !game.chat_open
                        && window.has_focus();
                    if grab != game.grabbed {
                        if grab {
                            game.grabbed = window
                                .set_cursor_grab(CursorGrabMode::Locked)
                                .or_else(|_| window.set_cursor_grab(CursorGrabMode::Confined))
                                .is_ok();
                        } else {
                            let _ = window.set_cursor_grab(CursorGrabMode::None);
                            game.grabbed = false;
                        }
                        window.set_cursor_visible(!game.grabbed);
                    }
                }
                Event::DeviceEvent {
                    event: DeviceEvent::MouseMotion { delta },
                    ..
                } if game.grabbed => {
                    let gain = mcrust::physics::sensitivity_scale(game.config.sensitivity);
                    game.player.look(
                        (delta.0 as f32 * gain) as f64,
                        (delta.1 as f32 * gain * if game.config.invert_mouse { -1.0 } else { 1.0 })
                            as f64,
                    );
                }
                Event::AboutToWait => window.request_redraw(),
                _ => {}
            }
        })
        .context("Window event loop failed")?;
    if let Some(error) = render_error.borrow_mut().take() {
        return Err(error.context("Vulkan frame failed"));
    }
    Ok(())
}
