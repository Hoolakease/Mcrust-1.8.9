//! Protocol-47 entity lifecycle. Fixed-point positions are retained as integers
//! so relative deltas do not accumulate floating-point error.
use crate::protocol::{Reader, Slot};
use anyhow::{ensure, Result};
use glam::{DVec3, IVec3};
use std::collections::HashMap;

#[derive(Clone, Debug, PartialEq)]
pub enum Metadata {
    Byte(i8),
    Short(i16),
    Int(i32),
    Float(f32),
    String(String),
    Slot(Option<Slot>),
    Position([i32; 3]),
    Rotation([f32; 3]),
}
pub fn metadata(r: &mut Reader<'_>) -> Result<HashMap<u8, Metadata>> {
    let mut fields = HashMap::new();
    loop {
        let header = r.u8()?;
        if header == 127 {
            break;
        }
        let value = match header >> 5 {
            0 => Metadata::Byte(r.u8()? as i8),
            1 => Metadata::Short(r.i16()?),
            2 => Metadata::Int(r.i32()?),
            3 => Metadata::Float(r.f32()?),
            4 => Metadata::String(r.string(32767)?),
            5 => Metadata::Slot(Slot::read(r)?),
            6 => Metadata::Position([r.i32()?, r.i32()?, r.i32()?]),
            _ => Metadata::Rotation([r.f32()?, r.f32()?, r.f32()?]),
        };
        fields.insert(header & 31, value);
    }
    Ok(fields)
}
#[derive(Clone, Debug)]
pub enum Kind {
    Player([u8; 16]),
    Mob(u8),
    Object { kind: u8, data: i32 },
    Painting { title: String, facing: u8 },
    Experience(i16),
    Lightning,
}
#[derive(Clone)]
pub struct Entity {
    pub id: i32,
    pub kind: Kind,
    pub fixed: IVec3,
    pub position: DVec3,
    pub previous: DVec3,
    pub target: DVec3,
    pub yaw: f32,
    pub pitch: f32,
    pub head_yaw: f32,
    pub velocity: DVec3,
    pub on_ground: bool,
    pub fields: HashMap<u8, Metadata>,
    pub equipment: HashMap<i16, Option<Slot>>,
    pub vehicle: Option<i32>,
    pub swing: u8,
    pub limb_swing: f32,
    pub limb_amount: f32,
    pub previous_limb_amount: f32,
    interpolation: u8,
}
impl Entity {
    pub fn new(id: i32, kind: Kind, fixed: IVec3, yaw: f32, pitch: f32) -> Self {
        let position = fixed.as_dvec3() / 32.0;
        Self {
            id,
            kind,
            fixed,
            position,
            previous: position,
            target: position,
            yaw,
            pitch,
            head_yaw: yaw,
            velocity: DVec3::ZERO,
            on_ground: false,
            fields: HashMap::new(),
            equipment: HashMap::new(),
            vehicle: None,
            swing: 0,
            limb_swing: 0.,
            limb_amount: 0.,
            previous_limb_amount: 0.,
            interpolation: 0,
        }
    }
    pub fn byte(&self, index: u8) -> i8 {
        match self.fields.get(&index) {
            Some(Metadata::Byte(n)) => *n,
            _ => 0,
        }
    }
    pub fn int(&self, index: u8) -> i32 {
        match self.fields.get(&index) {
            Some(Metadata::Int(n)) => *n,
            _ => self.byte(index) as i32,
        }
    }
    pub fn invisible(&self) -> bool {
        self.byte(0) & 0x20 != 0
    }
    fn retarget(&mut self) {
        self.target = self.fixed.as_dvec3() / 32.0;
        self.interpolation = 3;
    }
    pub fn tick(&mut self) {
        self.previous = self.position;
        if self.interpolation > 0 {
            self.position += (self.target - self.position) / self.interpolation as f64;
            self.interpolation -= 1;
        }
        let dx = (self.position.x - self.previous.x) as f32;
        let dz = (self.position.z - self.previous.z) as f32;
        let movement = ((dx * dx + dz * dz).sqrt() * 4.).min(1.);
        self.previous_limb_amount = self.limb_amount;
        self.limb_amount += (movement - self.limb_amount) * 0.4;
        self.limb_swing += self.limb_amount;
        self.swing = self.swing.saturating_sub(1);
    }
}
#[derive(Clone, Default)]
pub struct Profile {
    pub name: String,
    pub properties: Vec<(String, String, Option<String>)>,
    pub gamemode: i32,
    pub latency: i32,
    pub display: Option<String>,
}
#[derive(Default)]
pub struct Entities {
    pub entries: HashMap<i32, Entity>,
    pub profiles: HashMap<[u8; 16], Profile>,
    pub ticks: u64,
}
fn angle(r: &mut Reader<'_>) -> Result<f32> {
    Ok(r.u8()? as i8 as f32 * 360.0 / 256.0)
}
fn fixed(r: &mut Reader<'_>) -> Result<IVec3> {
    Ok(IVec3::new(r.i32()?, r.i32()?, r.i32()?))
}
fn velocity(r: &mut Reader<'_>) -> Result<DVec3> {
    Ok(DVec3::new(r.i16()? as f64, r.i16()? as f64, r.i16()? as f64) / 8000.0)
}
impl Entities {
    pub fn tick(&mut self) {
        self.ticks += 1;
        for e in self.entries.values_mut() {
            e.tick();
        }
    }
    pub fn handle(&mut self, packet: &[u8]) -> Result<bool> {
        let mut r = Reader::new(packet);
        let id = r.varint()?;
        match id {
            0x04 => {
                let entity = r.varint()?;
                let slot = r.i16()?;
                let stack = Slot::read(&mut r)?;
                if let Some(e) = self.entries.get_mut(&entity) {
                    e.equipment.insert(slot, stack);
                }
            }
            0x0b => {
                let entity = r.varint()?;
                let animation = r.u8()?;
                if animation == 0 {
                    if let Some(e) = self.entries.get_mut(&entity) {
                        e.swing = 6;
                    }
                }
            }
            0x0c => {
                let id = r.varint()?;
                let uuid = r.take(16)?.try_into()?;
                let fixed = fixed(&mut r)?;
                let yaw = angle(&mut r)?;
                let pitch = angle(&mut r)?;
                let held = r.i16()?;
                let mut e = Entity::new(id, Kind::Player(uuid), fixed, yaw, pitch);
                e.fields = metadata(&mut r)?;
                if held > 0 {
                    e.equipment.insert(
                        0,
                        Some(Slot {
                            id: held,
                            count: 1,
                            damage: 0,
                            nbt: vec![0],
                        }),
                    );
                }
                self.entries.insert(id, e);
            }
            0x0d => {
                let collected = r.varint()?;
                let _collector = r.varint()?;
                self.entries.remove(&collected);
            }
            0x0e => {
                let id = r.varint()?;
                let kind = r.u8()?;
                let fixed = fixed(&mut r)?;
                let pitch = angle(&mut r)?;
                let yaw = angle(&mut r)?;
                let data = r.i32()?;
                let mut e = Entity::new(id, Kind::Object { kind, data }, fixed, yaw, pitch);
                if data > 0 {
                    e.velocity = velocity(&mut r)?;
                }
                self.entries.insert(id, e);
            }
            0x0f => {
                let id = r.varint()?;
                let kind = r.u8()?;
                let fixed = fixed(&mut r)?;
                let yaw = angle(&mut r)?;
                let pitch = angle(&mut r)?;
                let head = angle(&mut r)?;
                let mut e = Entity::new(id, Kind::Mob(kind), fixed, yaw, pitch);
                e.head_yaw = head;
                e.velocity = velocity(&mut r)?;
                e.fields = metadata(&mut r)?;
                self.entries.insert(id, e);
            }
            0x10 => {
                let id = r.varint()?;
                let title = r.string(13)?;
                let position = r.position()?;
                let facing = r.u8()?;
                self.entries.insert(
                    id,
                    Entity::new(
                        id,
                        Kind::Painting { title, facing },
                        IVec3::from_array(position) * 32,
                        0.,
                        0.,
                    ),
                );
            }
            0x11 => {
                let id = r.varint()?;
                let fixed = fixed(&mut r)?;
                let value = r.i16()?;
                self.entries
                    .insert(id, Entity::new(id, Kind::Experience(value), fixed, 0., 0.));
            }
            0x12 => {
                let id = r.varint()?;
                let v = velocity(&mut r)?;
                if let Some(e) = self.entries.get_mut(&id) {
                    e.velocity = v;
                }
                return Ok(false);
            }
            0x13 => {
                let count = r.count(65536)?;
                for _ in 0..count {
                    self.entries.remove(&r.varint()?);
                }
            }
            0x14..=0x17 => {
                let entity = r.varint()?;
                let relative = if id == 0x15 || id == 0x17 {
                    Some(IVec3::new(
                        r.u8()? as i8 as i32,
                        r.u8()? as i8 as i32,
                        r.u8()? as i8 as i32,
                    ))
                } else {
                    None
                };
                let look = if id == 0x16 || id == 0x17 {
                    Some((angle(&mut r)?, angle(&mut r)?))
                } else {
                    None
                };
                let ground = if id != 0x14 { r.bool()? } else { false };
                if let Some(e) = self.entries.get_mut(&entity) {
                    if let Some(offset) = relative {
                        e.fixed += offset;
                    }
                    if let Some((yaw, pitch)) = look {
                        e.yaw = yaw;
                        e.pitch = pitch;
                    }
                    e.on_ground = ground;
                    e.retarget();
                }
            }
            0x18 => {
                let id = r.varint()?;
                let position = fixed(&mut r)?;
                let yaw = angle(&mut r)?;
                let pitch = angle(&mut r)?;
                let ground = r.bool()?;
                if let Some(e) = self.entries.get_mut(&id) {
                    e.fixed = position;
                    e.yaw = yaw;
                    e.pitch = pitch;
                    e.on_ground = ground;
                    e.retarget();
                }
            }
            0x19 => {
                let id = r.varint()?;
                let yaw = angle(&mut r)?;
                if let Some(e) = self.entries.get_mut(&id) {
                    e.head_yaw = yaw;
                }
            }
            0x1b => {
                let id = r.i32()?;
                let vehicle = r.i32()?;
                let _leash = r.bool()?;
                if let Some(e) = self.entries.get_mut(&id) {
                    e.vehicle = (vehicle >= 0).then_some(vehicle);
                }
            }
            0x1c => {
                let id = r.varint()?;
                let fields = metadata(&mut r)?;
                if let Some(e) = self.entries.get_mut(&id) {
                    e.fields.extend(fields);
                }
            }
            0x2c => {
                let id = r.varint()?;
                let _kind = r.u8()?;
                let fixed = fixed(&mut r)?;
                self.entries
                    .insert(id, Entity::new(id, Kind::Lightning, fixed, 0., 0.));
            }
            0x38 => {
                let action = r.varint()?;
                ensure!((0..=4).contains(&action), "invalid player list action");
                let count = r.count(4096)?;
                for _ in 0..count {
                    let uuid: [u8; 16] = r.take(16)?.try_into()?;
                    if action == 4 {
                        self.profiles.remove(&uuid);
                        continue;
                    }
                    let profile = self.profiles.entry(uuid).or_default();
                    match action {
                        0 => {
                            profile.name = r.string(16)?;
                            let n = r.count(64)?;
                            profile.properties.clear();
                            for _ in 0..n {
                                let name = r.string(32767)?;
                                let value = r.string(32767)?;
                                let signature = if r.bool()? {
                                    Some(r.string(32767)?)
                                } else {
                                    None
                                };
                                profile.properties.push((name, value, signature));
                            }
                            profile.gamemode = r.varint()?;
                            profile.latency = r.varint()?;
                            profile.display = if r.bool()? {
                                Some(r.string(32767)?)
                            } else {
                                None
                            };
                        }
                        1 => profile.gamemode = r.varint()?,
                        2 => profile.latency = r.varint()?,
                        3 => {
                            profile.display = if r.bool()? {
                                Some(r.string(32767)?)
                            } else {
                                None
                            }
                        }
                        _ => unreachable!(),
                    }
                }
            }
            _ => return Ok(false),
        }
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::{string, varint};
    #[test]
    fn spawn_relative_motion_teleport_and_destroy() {
        let mut state = Entities::default();
        let mut spawn = vec![0x0f, 7, 90];
        for n in [-32i32, 2048, 96] {
            spawn.extend(n.to_be_bytes());
        }
        spawn.extend([128, 0, 128]);
        spawn.extend([0; 6]);
        spawn.extend([0, 0, 127]);
        state.handle(&spawn).unwrap();
        assert_eq!(state.entries[&7].position, DVec3::new(-1., 64., 3.));
        state.handle(&[0x15, 7, 255, 1, 128, 1]).unwrap();
        for _ in 0..3 {
            state.tick();
        }
        assert_eq!(
            state.entries[&7].position,
            DVec3::new(-33. / 32., 2049. / 32., -1.)
        );
        assert!(state.entries[&7].limb_amount > 0.);
        assert!(state.entries[&7].limb_swing > 0.);
        let mut teleport = vec![0x18, 7];
        for n in [100i32, 200, 300] {
            teleport.extend(n.to_be_bytes());
        }
        teleport.extend([64, 0, 1]);
        state.handle(&teleport).unwrap();
        for _ in 0..3 {
            state.tick();
        }
        assert_eq!(state.entries[&7].yaw, 90.);
        assert_eq!(
            state.entries[&7].position,
            DVec3::new(100. / 32., 200. / 32., 300. / 32.)
        );
        state.handle(&[0x13, 1, 7]).unwrap();
        assert!(state.entries.is_empty());
    }
    #[test]
    fn metadata_all_types_and_limits() {
        let mut p = vec![0, 255, 33];
        p.extend((-23i16).to_be_bytes());
        p.push(66);
        p.extend(123i32.to_be_bytes());
        p.push(99);
        p.extend(0.5f32.to_be_bytes());
        p.push(132);
        string("name", &mut p);
        p.extend([165, 255, 255, 198]);
        for n in [1i32, 2, 3] {
            p.extend(n.to_be_bytes());
        }
        p.push(231);
        for n in [1f32, 2., 3.] {
            p.extend(n.to_be_bytes());
        }
        p.push(127);
        let fields = metadata(&mut Reader::new(&p)).unwrap();
        assert_eq!(fields.len(), 8);
        assert_eq!(fields[&0], Metadata::Byte(-1));
        assert_eq!(fields[&6], Metadata::Position([1, 2, 3]));
        assert!(metadata(&mut Reader::new(&[99, 0])).is_err());
    }
    #[test]
    fn object_velocity_only_for_positive_data() {
        let mut state = Entities::default();
        let mut p = vec![0x0e];
        varint(45, &mut p);
        p.push(60);
        for n in [0i32, 32, 0] {
            p.extend(n.to_be_bytes());
        }
        p.extend([0, 0]);
        p.extend(5i32.to_be_bytes());
        p.extend(8000i16.to_be_bytes());
        p.extend([0; 4]);
        state.handle(&p).unwrap();
        assert_eq!(state.entries[&45].velocity.x, 1.);
    }
}
