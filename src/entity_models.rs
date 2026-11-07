//! Original constructor geometry. Per-entity animation/layer parity is tracked separately.
use crate::assets::{Assets, Vertex};
use anyhow::Result;
use glam::{Mat4, Vec3};
use mcrust::entity::{Entities, Entity, Kind, Metadata};
use mcrust::java_math::{cos, sin};
use serde::Deserialize;
use std::collections::HashMap;
#[derive(Deserialize)]
struct Model {
    parts: Vec<Part>,
}
#[derive(Deserialize)]
struct Part {
    name: String,
    parent: i32,
    pivot: [f32; 3],
    rotation: [f32; 3],
    visible: bool,
    boxes: Vec<[f32; 12]>,
}
pub struct Models {
    models: HashMap<String, Model>,
    paintings: HashMap<String, [u16; 4]>,
}
struct ModelInstance<'a> {
    name: &'a str,
    texture: &'a str,
    entity: &'a Entity,
    position: Vec3,
    scale: f32,
    time: f32,
}
pub const MOBS: &[(u8, &str, &str, f32)] = &[
    (30, "ModelArmorStand", "armorstand/wood", 1.),
    (50, "ModelCreeper", "creeper/creeper", 1.),
    (51, "ModelSkeleton", "skeleton/skeleton", 1.),
    (52, "ModelSpider", "spider/spider", 1.),
    (53, "ModelZombie", "zombie/zombie", 6.),
    (54, "ModelZombie", "zombie/zombie", 1.),
    (55, "ModelSlime", "slime/slime", 1.),
    (56, "ModelGhast", "ghast/ghast", 4.5),
    (57, "ModelZombie", "zombie_pigman", 1.),
    (58, "ModelEnderman", "enderman/enderman", 1.),
    (59, "ModelSpider", "spider/cave_spider", 0.7),
    (60, "ModelSilverfish", "silverfish", 1.),
    (61, "ModelBlaze", "blaze", 1.),
    (62, "ModelMagmaCube", "slime/magmacube", 1.),
    (63, "ModelDragon", "enderdragon/dragon", 1.),
    (64, "ModelWither", "wither/wither", 2.),
    (65, "ModelBat", "bat", 0.35),
    (66, "ModelWitch", "witch", 0.9375),
    (67, "ModelEnderMite", "endermite", 1.),
    (68, "ModelGuardian", "guardian", 1.),
    (90, "ModelPig", "pig/pig", 1.),
    (91, "ModelSheep2", "sheep/sheep", 1.),
    (92, "ModelCow", "cow/cow", 1.),
    (93, "ModelChicken", "chicken", 1.),
    (94, "ModelSquid", "squid", 1.),
    (95, "ModelWolf", "wolf/wolf", 1.),
    (96, "ModelCow", "cow/mooshroom", 1.),
    (97, "ModelSnowMan", "snowman", 1.),
    (98, "ModelOcelot", "cat/ocelot", 1.),
    (99, "ModelIronGolem", "iron_golem", 1.),
    (100, "ModelHorse", "horse/horse_white", 1.),
    (101, "ModelRabbit", "rabbit/brown", 0.6),
    (120, "ModelVillager", "villager/villager", 0.9375),
];
impl Models {
    pub fn load() -> Result<Self> {
        Ok(Self {
            models: serde_json::from_str(include_str!("../data/entity-models.json"))?,
            paintings: serde_json::from_str(include_str!("../data/paintings.json"))?,
        })
    }
    pub fn scene(
        &self,
        assets: &Assets,
        entities: &Entities,
        skins: &mcrust::skin::Skins,
        alpha: f32,
        camera_yaw: f32,
    ) -> Vec<Vertex> {
        let mut out = Vec::new();
        for e in entities.entries.values() {
            if e.invisible() {
                continue;
            }
            let pos = e.previous.lerp(e.position, alpha as f64).as_vec3();
            match &e.kind {
                Kind::Player(uuid) => {
                    let skin = skins.get(*uuid);
                    self.model(
                        &mut out,
                        assets,
                        ModelInstance {
                            name: if skin.slim {
                                "ModelPlayerSlim"
                            } else {
                                "ModelPlayer"
                            },
                            texture: &skin.texture,
                            entity: e,
                            position: pos,
                            scale: 0.9375,
                            time: entities.ticks as f32 + alpha,
                        },
                    )
                }
                Kind::Mob(id) => {
                    if let Some((_, model, texture, scale)) =
                        MOBS.iter().find(|(kind, _, _, _)| kind == id)
                    {
                        let mut texture = *texture;
                        let mut model = *model;
                        let mut scale = *scale;
                        if matches!(id, 55 | 62) {
                            scale *= e.byte(16).max(1) as f32;
                        }
                        if *id == 54 && e.byte(13) != 0 {
                            model = "ModelZombieVillager";
                            texture = "zombie/zombie_villager";
                        }
                        if matches!(id, 54 | 57 | 90..=93 | 95 | 98 | 100 | 101 | 120)
                            && e.int(12) < 0
                        {
                            scale *= 0.5;
                        }
                        if *id == 68 && e.byte(16) & 4 != 0 {
                            scale *= 2.35;
                            texture = "guardian_elder";
                        }
                        if *id == 30 && e.byte(10) & 1 != 0 {
                            scale *= 0.5;
                        }
                        self.model(
                            &mut out,
                            assets,
                            ModelInstance {
                                name: model,
                                texture,
                                entity: e,
                                position: pos,
                                scale,
                                time: entities.ticks as f32 + alpha,
                            },
                        );
                        if *id == 91 && e.byte(16) & 16 == 0 {
                            self.model(
                                &mut out,
                                assets,
                                ModelInstance {
                                    name: "ModelSheep1",
                                    texture: "sheep/sheep_fur",
                                    entity: e,
                                    position: pos,
                                    scale,
                                    time: entities.ticks as f32 + alpha,
                                },
                            );
                        }
                    }
                }
                Kind::Object { kind, data } => match kind {
                    1 => self.model(
                        &mut out,
                        assets,
                        ModelInstance {
                            name: "ModelBoat",
                            texture: "boat",
                            entity: e,
                            position: pos,
                            scale: 1.,
                            time: 0.,
                        },
                    ),
                    10 => self.model(
                        &mut out,
                        assets,
                        ModelInstance {
                            name: "ModelMinecart",
                            texture: "minecart",
                            entity: e,
                            position: pos,
                            scale: 1.,
                            time: 0.,
                        },
                    ),
                    51 => self.crystal(&mut out, assets, pos, entities.ticks as f32 + alpha),
                    77 => self.model(
                        &mut out,
                        assets,
                        ModelInstance {
                            name: "ModelLeashKnot",
                            texture: "lead_knot",
                            entity: e,
                            position: pos,
                            scale: 1.,
                            time: 0.,
                        },
                    ),
                    78 => self.model(
                        &mut out,
                        assets,
                        ModelInstance {
                            name: "ModelArmorStand",
                            texture: "armorstand/wood",
                            entity: e,
                            position: pos,
                            scale: 1.,
                            time: 0.,
                        },
                    ),
                    50 | 70 => {
                        let state = if *kind == 50 {
                            46 << 4
                        } else {
                            ((*data & 4095) << 4 | (*data >> 12 & 15)) as u16
                        };
                        for mut v in assets.block_vertices(state) {
                            v.position = (Vec3::from_array(v.position) + pos
                                - Vec3::new(0.5, 0., 0.5))
                            .to_array();
                            out.push(v);
                        }
                    }
                    2 => {
                        if let Some(Metadata::Slot(Some(slot))) = e.fields.get(&10) {
                            let age = entities.ticks as f32 + alpha;
                            let center = pos + Vec3::Y * ((age / 10.).sin() * 0.1 + 0.2);
                            if slot.id < 256 && slot.id > 0 {
                                let matrix = Mat4::from_translation(center)
                                    * Mat4::from_rotation_y(age / 20.)
                                    * Mat4::from_scale(Vec3::splat(0.5));
                                for mut v in
                                    assets.block_vertices((slot.id as u16) << 4 | slot.damage & 15)
                                {
                                    v.position = matrix
                                        .transform_point3(
                                            Vec3::from_array(v.position) - Vec3::splat(0.5),
                                        )
                                        .to_array();
                                    out.push(v);
                                }
                            } else {
                                self.item(
                                    &mut out,
                                    assets,
                                    slot.id as u16,
                                    center,
                                    camera_yaw,
                                    0.25,
                                );
                            }
                        }
                    }
                    60 => self.arrow(&mut out, assets, e, pos),
                    66 => self.model(
                        &mut out,
                        assets,
                        ModelInstance {
                            name: "ModelSkeletonHead",
                            texture: if e.byte(10) != 0 {
                                "wither/wither_invulnerable"
                            } else {
                                "wither/wither"
                            },
                            entity: e,
                            position: pos,
                            scale: 1.,
                            time: 0.,
                        },
                    ),
                    90 => {
                        let uv = [[16., 32.], [32., 32.], [32., 48.], [16., 48.]]
                            .map(|[u, v]| assets.entity_uv("particles", u, v, [256., 256.]));
                        billboard(&mut out, pos, camera_yaw, 0.25, uv);
                    }
                    63..=65 | 71..=73 | 75 | 76 => {
                        let item = match kind {
                            63 | 64 => 385,
                            65 => 368,
                            71 => 389,
                            72 => 381,
                            73 => 373,
                            75 => 384,
                            76 => 401,
                            _ => 346,
                        };
                        self.item(
                            &mut out,
                            assets,
                            item,
                            pos,
                            camera_yaw,
                            if *kind == 63 { 1.0 } else { 0.25 },
                        );
                    }
                    61 | 62 => self.item(
                        &mut out,
                        assets,
                        if *kind == 61 { 332 } else { 344 },
                        pos,
                        camera_yaw,
                        0.25,
                    ),
                    _ => {}
                },
                Kind::Experience(value) => {
                    let tile = if *value >= 2477 {
                        10
                    } else if *value >= 1237 {
                        9
                    } else if *value >= 617 {
                        8
                    } else if *value >= 307 {
                        7
                    } else if *value >= 149 {
                        6
                    } else if *value >= 73 {
                        5
                    } else if *value >= 37 {
                        4
                    } else if *value >= 17 {
                        3
                    } else if *value >= 7 {
                        2
                    } else if *value >= 3 {
                        1
                    } else {
                        0
                    };
                    let u = (tile % 4) as f32 * 16.;
                    let v = (tile / 4) as f32 * 16.;
                    let uv = [[u, v], [u + 16., v], [u + 16., v + 16.], [u, v + 16.]]
                        .map(|[u, v]| assets.entity_uv("experience_orb", u, v, [64., 64.]));
                    billboard(&mut out, pos + Vec3::Y * 0.2, camera_yaw, 0.25, uv);
                }
                Kind::Painting { title, facing } => {
                    self.painting(&mut out, assets, title, *facing, pos)
                }
                Kind::Lightning => {
                    for i in 0..8 {
                        let y = i as f32 * 2.;
                        let uv = assets.item_uv(399);
                        billboard(
                            &mut out,
                            pos + Vec3::new((i as f32 * 4.).sin() * 0.3, y, 0.),
                            camera_yaw,
                            0.3,
                            uv,
                        );
                    }
                }
            }
        }
        out
    }
    fn model(&self, out: &mut Vec<Vertex>, assets: &Assets, instance: ModelInstance<'_>) {
        let ModelInstance {
            name,
            texture,
            entity: e,
            position: pos,
            scale,
            time,
        } = instance;
        let Some(model) = self.models.get(name) else {
            return;
        };
        let flip = Mat4::from_scale(Vec3::new(-scale, -scale, scale) / 16.);
        let root = match name {
            "ModelBoat" => {
                Mat4::from_translation(pos + Vec3::Y * 0.25)
                    * Mat4::from_rotation_y((180. - e.yaw).to_radians())
                    * flip
            }
            "ModelMinecart" => {
                Mat4::from_translation(pos + Vec3::Y * 0.375)
                    * Mat4::from_rotation_y((180. - e.yaw).to_radians())
                    * Mat4::from_rotation_z(-e.pitch.to_radians())
                    * flip
            }
            "ModelLeashKnot" | "ModelSkeletonHead" => Mat4::from_translation(pos) * flip,
            _ => {
                Mat4::from_translation(pos)
                    * Mat4::from_rotation_y((180. - e.yaw).to_radians())
                    * flip
                    * Mat4::from_translation(Vec3::new(0., -24.125, 0.))
            }
        };
        let alpha = time.fract();
        let amount = e.previous_limb_amount + (e.limb_amount - e.previous_limb_amount) * alpha;
        let phase = e.limb_swing - e.limb_amount * (1. - alpha);
        let swing = cos(phase * 0.6662) * amount * 1.4;
        let opposite = cos(phase * 0.6662 + std::f32::consts::PI) * amount * 1.4;
        let mut transforms = Vec::new();
        for (index, part) in model.parts.iter().enumerate() {
            let mut rot = Vec3::from_array(part.rotation);
            let mut pivot = Vec3::from_array(part.pivot);
            let label = part.name.to_ascii_lowercase();
            if label.contains("head") && !label.contains("wear") {
                rot.y += if name == "ModelSkeletonHead" {
                    e.yaw
                } else {
                    e.head_yaw - e.yaw
                }
                .to_radians();
                rot.x += e.pitch.to_radians();
            }
            if label.contains("rightleg") || label == "leg1" || label == "leg4" {
                rot.x += swing;
            } else if label.contains("leftleg") || label == "leg2" || label == "leg3" {
                rot.x += opposite;
            }
            if label.contains("rightarm") {
                rot.x -= swing * 0.5;
                if label.contains("wear") {
                    pivot = Vec3::new(-5., 2., 0.);
                }
            } else if label.contains("leftarm") {
                rot.x += swing * 0.5;
            }
            // These rotations are assigned by the Java model's animation
            // method, rather than its constructor. Keep them in model space.
            if matches!(
                name,
                "ModelPig" | "ModelCow" | "ModelSheep1" | "ModelSheep2" | "ModelChicken"
            ) && label == "body"
            {
                rot.x = std::f32::consts::FRAC_PI_2;
            }
            if name == "ModelChicken" && matches!(label.as_str(), "bill" | "chin") {
                rot.x = e.pitch.to_radians();
                rot.y = (e.head_yaw - e.yaw).to_radians();
            }
            if name == "ModelWolf" {
                if matches!(label.as_str(), "wolfbody" | "wolfmane") {
                    rot.x = std::f32::consts::FRAC_PI_2;
                }
                if label == "wolfmane" {
                    pivot.z = -3.;
                }
                if label == "wolftail" {
                    rot.x = (0.55
                        - 0.02
                            * (20.
                                - e.fields
                                    .get(&18)
                                    .and_then(|v| {
                                        if let Metadata::Float(h) = v {
                                            Some(*h)
                                        } else {
                                            None
                                        }
                                    })
                                    .unwrap_or(20.)))
                        * std::f32::consts::PI;
                }
                if matches!(label.as_str(), "wolfleg1" | "wolfleg4") {
                    rot.x = swing;
                }
                if matches!(label.as_str(), "wolfleg2" | "wolfleg3") {
                    rot.x = opposite;
                }
            }
            if name == "ModelSpider" {
                if let Some(n) = label
                    .strip_prefix("spiderleg")
                    .and_then(|s| s.parse::<usize>().ok())
                    .filter(|n| (1..=8).contains(n))
                {
                    let pair = (n - 1) / 2;
                    let side = if n % 2 == 1 { 1. } else { -1. };
                    let offset = [
                        0.,
                        std::f32::consts::PI,
                        std::f32::consts::FRAC_PI_2,
                        std::f32::consts::PI * 1.5,
                    ][pair];
                    rot.y = side
                        * ([
                            std::f32::consts::FRAC_PI_4,
                            std::f32::consts::FRAC_PI_8,
                            -std::f32::consts::FRAC_PI_8,
                            -std::f32::consts::FRAC_PI_4,
                        ][pair]
                            - cos(phase * 0.6662 * 2. + offset) * 0.4 * amount);
                    rot.z = side
                        * (-std::f32::consts::FRAC_PI_4
                            * if pair == 1 || pair == 2 { 0.74 } else { 1. }
                            + (sin(phase * 0.6662 + offset) * 0.4).abs() * amount);
                }
            }
            if matches!(name, "ModelZombie" | "ModelZombieVillager")
                && matches!(label.as_str(), "bipedrightarm" | "bipedleftarm")
            {
                let sign = if label == "bipedrightarm" { 1. } else { -1. };
                let attack = if e.swing == 0 {
                    0.
                } else {
                    (6. - e.swing as f32 + alpha) / 6.
                };
                let f = sin(attack * std::f32::consts::PI);
                let f1 = sin((1. - (1. - attack) * (1. - attack)) * std::f32::consts::PI);
                rot = Vec3::new(
                    -std::f32::consts::FRAC_PI_2 - (f * 1.2 - f1 * 0.4)
                        + sign * sin(time * 0.067) * 0.05,
                    -sign * (0.1 - f * 0.6),
                    sign * (cos(time * 0.09) * 0.05 + 0.05),
                );
            }
            if name == "ModelArmorStand" {
                let pose = match label.as_str() {
                    "bipedhead" => Some((11, [0., 0., 0.])),
                    "bipedbody" | "standrightside" | "standleftside" | "standwaist" => {
                        Some((12, [0., 0., 0.]))
                    }
                    "bipedleftarm" => Some((13, [-10., 0., -10.])),
                    "bipedrightarm" => Some((14, [-15., 0., 10.])),
                    "bipedleftleg" => Some((15, [-1., 0., -1.])),
                    "bipedrightleg" => Some((16, [1., 0., 1.])),
                    _ => None,
                };
                if let Some((index, default)) = pose {
                    let pose = match e.fields.get(&index) {
                        Some(Metadata::Rotation(v)) => *v,
                        _ => default,
                    };
                    rot = Vec3::from_array(pose) * std::f32::consts::PI / 180.;
                }
                if label == "standbase" {
                    rot = Vec3::new(0., -e.yaw.to_radians(), 0.);
                }
            }
            let local = Mat4::from_translation(pivot)
                * Mat4::from_rotation_z(rot.z)
                * Mat4::from_rotation_y(rot.y)
                * Mat4::from_rotation_x(rot.x);
            let transform = if part.parent >= 0 && (part.parent as usize) < index {
                transforms[part.parent as usize] * local
            } else {
                root * local
            };
            transforms.push(transform);
            if !part.visible
                || label.contains("cape")
                || label.contains("deadmau5")
                || label.contains("saddle")
                || label.contains("bag")
                || (name == "ModelArmorStand"
                    && (label == "bipedheadwear"
                        || (label.contains("arm") && e.byte(10) & 4 == 0)
                        || (label == "standbase" && e.byte(10) & 8 != 0)))
            {
                continue;
            }
            for b in &part.boxes {
                emit_box(out, assets, texture, b, transform);
            }
        }
    }
    fn crystal(&self, out: &mut Vec<Vertex>, assets: &Assets, pos: Vec3, age: f32) {
        let Some(model) = self.models.get("ModelEnderCrystal") else {
            return;
        };
        let phase = sin(age * 0.2) / 2. + 0.5;
        let bob = (phase * phase + phase) * 0.2;
        let base = Mat4::from_translation(pos)
            * Mat4::from_scale(Vec3::splat(2.))
            * Mat4::from_translation(Vec3::new(0., -0.5, 0.));
        let rotation = Mat4::from_rotation_y((age * 3.).to_radians());
        let diagonal =
            Mat4::from_axis_angle(Vec3::new(1., 0., 1.).normalize(), 60_f32.to_radians());
        let mut glass =
            base * rotation * Mat4::from_translation(Vec3::new(0., 0.8 + bob, 0.)) * diagonal;
        for (name, matrix) in [
            ("base", base),
            ("glass", glass),
            ("glass", {
                glass = glass * Mat4::from_scale(Vec3::splat(0.875)) * diagonal * rotation;
                glass
            }),
            (
                "cube",
                glass * Mat4::from_scale(Vec3::splat(0.875)) * diagonal * rotation,
            ),
        ] {
            if let Some(part) = model.parts.iter().find(|part| part.name == name) {
                for b in &part.boxes {
                    emit_box(
                        out,
                        assets,
                        "endercrystal/endercrystal",
                        b,
                        matrix * Mat4::from_scale(Vec3::splat(1. / 16.)),
                    );
                }
            }
        }
    }
    fn painting(
        &self,
        out: &mut Vec<Vertex>,
        assets: &Assets,
        title: &str,
        facing: u8,
        anchor: Vec3,
    ) {
        let &[w, h, u, v] = self.paintings.get(title).unwrap_or(&[16, 16, 0, 0]);
        let center = hanging_center(anchor, facing, w, h);
        let matrix = Mat4::from_translation(center)
            * Mat4::from_rotation_y((180. - (facing & 3) as f32 * 90.).to_radians())
            * Mat4::from_scale(Vec3::splat(1. / 16.));
        for i in 0..w / 16 {
            for j in 0..h / 16 {
                let x0 = -(w as f32) / 2. + (i * 16) as f32;
                let x1 = x0 + 16.;
                let y0 = -(h as f32) / 2. + (j * 16) as f32;
                let y1 = y0 + 16.;
                let u0 = (u + w - (i + 1) * 16) as f32;
                let u1 = u0 + 16.;
                let v0 = (v + h - (j + 1) * 16) as f32;
                let v1 = v0 + 16.;
                // RenderPainting's six faces per 16-pixel tile, including its
                // half-pixel strips on the wooden edges of the painting atlas.
                let faces = [
                    (
                        [
                            [x1, y0, -0.5],
                            [x0, y0, -0.5],
                            [x0, y1, -0.5],
                            [x1, y1, -0.5],
                        ],
                        [[u0, v1], [u1, v1], [u1, v0], [u0, v0]],
                    ),
                    (
                        [[x1, y1, 0.5], [x0, y1, 0.5], [x0, y0, 0.5], [x1, y0, 0.5]],
                        [[192., 0.], [208., 0.], [208., 16.], [192., 16.]],
                    ),
                    (
                        [[x1, y1, -0.5], [x0, y1, -0.5], [x0, y1, 0.5], [x1, y1, 0.5]],
                        [[192., 0.5], [208., 0.5], [208., 0.], [192., 0.]],
                    ),
                    (
                        [[x1, y0, 0.5], [x0, y0, 0.5], [x0, y0, -0.5], [x1, y0, -0.5]],
                        [[192., 0.5], [208., 0.5], [208., 0.], [192., 0.]],
                    ),
                    (
                        [[x1, y1, 0.5], [x1, y0, 0.5], [x1, y0, -0.5], [x1, y1, -0.5]],
                        [[192.5, 0.], [192.5, 16.], [192., 16.], [192., 0.]],
                    ),
                    (
                        [[x0, y1, -0.5], [x0, y0, -0.5], [x0, y0, 0.5], [x0, y1, 0.5]],
                        [[192.5, 0.], [192.5, 16.], [192., 16.], [192., 0.]],
                    ),
                ];
                for (points, uv) in faces {
                    textured_quad(out, assets, "painting", matrix, points, uv);
                }
            }
        }
    }
    fn item(
        &self,
        out: &mut Vec<Vertex>,
        assets: &Assets,
        id: u16,
        pos: Vec3,
        yaw: f32,
        size: f32,
    ) {
        billboard(out, pos, yaw, size, assets.item_uv(id));
    }
    fn arrow(&self, out: &mut Vec<Vertex>, assets: &Assets, e: &Entity, pos: Vec3) {
        let transform = Mat4::from_translation(pos)
            * Mat4::from_rotation_y(e.yaw.to_radians())
            * Mat4::from_rotation_z(e.pitch.to_radians())
            * Mat4::from_scale(Vec3::splat(0.05625));
        let b = [-7., -0.5, -0.5, 14., 1., 1., 0., 0., 0., 0., 32., 32.];
        emit_box(out, assets, "arrow", &b, transform);
    }
    pub fn hand(
        &self,
        assets: &Assets,
        swing: f32,
        held: Option<(u16, u16)>,
        skin: &mcrust::skin::Skin,
        equip: f32,
    ) -> Vec<Vertex> {
        let mut out = Vec::new();
        let s = swing.clamp(0., 1.);
        let f = (s.sqrt() * std::f32::consts::PI).sin();
        let g = (s * s * std::f32::consts::PI).sin();
        if let Some((id, meta)) = held {
            let matrix =
                Mat4::from_translation(Vec3::new(
                    -0.4 * f,
                    0.2 * (s.sqrt() * std::f32::consts::TAU).sin(),
                    -0.2 * (s * std::f32::consts::PI).sin(),
                )) * Mat4::from_translation(Vec3::new(0.56, -0.52 - equip * 0.6, -0.71999997))
                    * Mat4::from_rotation_y(45_f32.to_radians())
                    * Mat4::from_rotation_y((-g * 20.).to_radians())
                    * Mat4::from_rotation_z((-f * 20.).to_radians())
                    * Mat4::from_rotation_x((-f * 80.).to_radians())
                    * Mat4::from_scale(Vec3::splat(0.4));
            if id < 256 {
                for mut v in assets.block_vertices(id << 4 | meta.min(15)) {
                    v.position = matrix
                        .transform_point3(Vec3::from_array(v.position) - Vec3::splat(0.5))
                        .to_array();
                    out.push(v);
                }
            } else {
                let matrix = matrix
                    * Mat4::from_scale(Vec3::splat(2.0))
                    * assets.item_firstperson(id)
                    * Mat4::from_scale(Vec3::splat(0.5));
                let uv = assets.item_uv(id);
                for z in [-0.03125, 0.03125] {
                    let points = [
                        [-0.5, 0.5, z],
                        [0.5, 0.5, z],
                        [0.5, -0.5, z],
                        [-0.5, -0.5, z],
                    ]
                    .map(|p| matrix.transform_point3(Vec3::from_array(p)));
                    for i in [0, 1, 2, 0, 2, 3] {
                        out.push(Vertex {
                            position: points[i].to_array(),
                            uv: uv[i],
                            color: [1.; 3],
                        });
                    }
                }
            }
            return out;
        }
        let transform =
            Mat4::from_translation(Vec3::new(
                -0.3 * f,
                0.4 * (s.sqrt() * std::f32::consts::TAU).sin(),
                -0.4 * (s * std::f32::consts::PI).sin(),
            )) * Mat4::from_translation(Vec3::new(0.64000005, -0.6 - equip * 0.6, -0.71999997))
                * Mat4::from_rotation_y(45_f32.to_radians())
                * Mat4::from_rotation_y((f * 70.).to_radians())
                * Mat4::from_rotation_z((-g * 20.).to_radians())
                * Mat4::from_translation(Vec3::new(-1., 3.6, 3.5))
                * Mat4::from_rotation_z(120_f32.to_radians())
                * Mat4::from_rotation_x(200_f32.to_radians())
                * Mat4::from_rotation_y((-135_f32).to_radians())
                * Mat4::from_translation(Vec3::new(5.6, 0., 0.))
                * Mat4::from_scale(Vec3::splat(1. / 16.));
        if let Some(model) = self.models.get(if skin.slim {
            "ModelPlayerSlim"
        } else {
            "ModelPlayer"
        }) {
            for part in &model.parts {
                if part.name == "bipedRightArm" || part.name == "bipedRightArmwear" {
                    let matrix = transform
                        * Mat4::from_translation(Vec3::new(
                            -5.,
                            if skin.slim { 2.5 } else { 2. },
                            0.,
                        ));
                    for b in &part.boxes {
                        emit_box(&mut out, assets, &skin.texture, b, matrix);
                    }
                }
            }
        }
        out
    }
}
fn hanging_center(anchor: Vec3, facing: u8, width: u16, height: u16) -> Vec3 {
    let forward = [Vec3::Z, Vec3::NEG_X, Vec3::NEG_Z, Vec3::X][(facing & 3) as usize];
    let left = Vec3::new(forward.z, 0., -forward.x);
    anchor + Vec3::splat(0.5) - forward * 0.46875
        + left * if width.is_multiple_of(32) { 0.5 } else { 0. }
        + Vec3::Y * if height.is_multiple_of(32) { 0.5 } else { 0. }
}
fn textured_quad(
    out: &mut Vec<Vertex>,
    assets: &Assets,
    texture: &str,
    matrix: Mat4,
    points: [[f32; 3]; 4],
    uv: [[f32; 2]; 4],
) {
    let points = points.map(|p| matrix.transform_point3(Vec3::from_array(p)).to_array());
    let uv = uv.map(|[u, v]| assets.entity_uv(texture, u, v, [256., 256.]));
    for i in [0, 1, 2, 0, 2, 3] {
        out.push(Vertex {
            position: points[i],
            uv: uv[i],
            color: [1.; 3],
        });
    }
}
fn billboard(out: &mut Vec<Vertex>, pos: Vec3, yaw: f32, size: f32, uv: [[f32; 2]; 4]) {
    let r = Mat4::from_rotation_y((-yaw).to_radians());
    let points = [
        [-size, size, 0.],
        [size, size, 0.],
        [size, -size, 0.],
        [-size, -size, 0.],
    ]
    .map(|p| pos + r.transform_vector3(Vec3::from_array(p)));
    for i in [0, 1, 2, 0, 2, 3] {
        out.push(Vertex {
            position: points[i].to_array(),
            uv: uv[i],
            color: [1.; 3],
        });
    }
}
fn emit_box(out: &mut Vec<Vertex>, assets: &Assets, texture: &str, b: &[f32; 12], transform: Mat4) {
    let [x, y, z, w, h, d, inflate, u, v, mirror, tw, th] = *b;
    let mut min = Vec3::new(x, y, z) - Vec3::splat(inflate);
    let mut max = Vec3::new(x + w, y + h, z + d) + Vec3::splat(inflate);
    if mirror != 0. {
        std::mem::swap(&mut min.x, &mut max.x);
    }
    let points = [
        [min.x, min.y, min.z],
        [max.x, min.y, min.z],
        [max.x, max.y, min.z],
        [min.x, max.y, min.z],
        [min.x, min.y, max.z],
        [max.x, min.y, max.z],
        [max.x, max.y, max.z],
        [min.x, max.y, max.z],
    ]
    .map(|p| transform.transform_point3(Vec3::from_array(p)));
    let faces = [
        ([5, 1, 2, 6], [u + d + w, v + d, u + d + w + d, v + d + h]),
        ([0, 4, 7, 3], [u, v + d, u + d, v + d + h]),
        ([5, 4, 0, 1], [u + d, v, u + d + w, v + d]),
        ([2, 3, 7, 6], [u + d + w, v + d, u + d + w + w, v]),
        ([1, 0, 3, 2], [u + d, v + d, u + d + w, v + d + h]),
        (
            [4, 5, 6, 7],
            [u + d + w + d, v + d, u + d + w + d + w, v + d + h],
        ),
    ];
    for (ids, [u0, v0, u1, v1]) in faces {
        let normal = (points[ids[1]] - points[ids[0]])
            .cross(points[ids[2]] - points[ids[0]])
            .normalize_or_zero();
        let shade = (0.4
            + 0.6 * normal.dot(Vec3::new(0.2, 1.0, -0.7).normalize()).max(0.0)
            + 0.6 * normal.dot(Vec3::new(-0.2, 1.0, 0.7).normalize()).max(0.0))
        .min(1.0);
        let uv = [[u1, v0], [u0, v0], [u0, v1], [u1, v1]]
            .map(|[u, v]| assets.entity_uv(texture, u, v, [tw, th]));
        for i in [0, 1, 2, 0, 2, 3] {
            out.push(Vertex {
                position: points[ids[i]].to_array(),
                uv: uv[i],
                color: [shade; 3],
            });
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn original_models_cover_all_living_network_ids() {
        let models = Models::load().unwrap();
        assert_eq!(models.models.len(), 47);
        for (_, model, _, _) in MOBS {
            assert!(models.models.contains_key(*model));
        }
        let player = &models.models["ModelPlayer"];
        assert!(player
            .parts
            .iter()
            .any(|p| p.name == "bipedRightArm" && p.boxes[0][3..6] == [4., 12., 4.]));
        assert!(models.models["ModelEnderCrystal"]
            .parts
            .iter()
            .any(|p| p.name == "base"));
        assert_eq!(models.paintings.len(), 26);
        assert_eq!(models.paintings["Pointer"], [64, 64, 0, 192]);
        for [w, h, u, v] in models.paintings.values() {
            assert!(w.is_multiple_of(16) && h.is_multiple_of(16));
            assert!(u + w <= 256 && v + h <= 256);
        }
    }
}
