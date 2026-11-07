use anyhow::{Context, Result};
use bytemuck::{Pod, Zeroable};
use glam::{Mat3, Mat4, Vec3};
use image::{imageops, Rgba, RgbaImage};
use mcrust::world::{opaque, ChunkPos, World};
use serde_json::Value;
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct Vertex {
    pub position: [f32; 3],
    pub uv: [f32; 2],
    pub color: [f32; 3],
}
#[derive(Clone)]
struct Quad {
    vertices: [Vertex; 4],
    cull: Option<[i32; 3]>,
}
pub struct Assets {
    pub atlas: RgbaImage,
    tiles: HashMap<String, (u32, u32)>,
    models: HashMap<u16, Vec<Quad>>,
    raw: HashMap<String, Value>,
    registry: HashMap<String, String>,
    item_textures: HashMap<u16, String>,
    item_firstperson: HashMap<u16, Mat4>,
    entity_textures: HashMap<String, [u32; 4]>,
    root: PathBuf,
    pub missing_models: usize,
}
const TILE: u32 = 16;
const CELL: u32 = 18;
const ATLAS: u32 = 2048;
const FACES: [(&str, [i32; 3], f32); 6] = [
    ("down", [0, -1, 0], 0.5),
    ("up", [0, 1, 0], 1.0),
    ("north", [0, 0, -1], 0.8),
    ("south", [0, 0, 1], 0.8),
    ("west", [-1, 0, 0], 0.6),
    ("east", [1, 0, 0], 0.6),
];

impl Assets {
    pub fn load(root: &Path) -> Result<Self> {
        let root = if root.join("minecraft").is_dir() {
            root.join("minecraft")
        } else {
            root.to_path_buf()
        };
        let textures = root.join("textures/blocks");
        let mut paths = std::fs::read_dir(&textures)
            .with_context(|| {
                format!(
                    "Cannot read {}. Use --assets to select the assets folder.",
                    textures.display()
                )
            })?
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| p.extension().is_some_and(|e| e == "png"))
            .collect::<Vec<_>>();
        paths.extend(
            std::fs::read_dir(root.join("textures/items"))?
                .filter_map(|e| e.ok().map(|e| e.path()))
                .filter(|p| p.extension().is_some_and(|e| e == "png")),
        );
        paths.sort();
        let mut a = Self {
            atlas: RgbaImage::new(ATLAS, ATLAS),
            tiles: HashMap::new(),
            models: HashMap::new(),
            raw: HashMap::new(),
            registry: serde_json::from_str(include_str!("../data/blocks.json"))?,
            item_textures: HashMap::new(),
            item_firstperson: HashMap::new(),
            entity_textures: HashMap::new(),
            root,
            missing_models: 0,
        };
        let mut missing = RgbaImage::new(16, 16);
        for (x, y, p) in missing.enumerate_pixels_mut() {
            *p = Rgba(if (x / 8 + y / 8) % 2 == 0 {
                [255, 0, 255, 255]
            } else {
                [0, 0, 0, 255]
            });
        }
        a.insert_tile("missing", 0, &missing);
        for (i, path) in paths.iter().enumerate() {
            let img = image::open(path)?.into_rgba8();
            let frame = imageops::crop_imm(&img, 0, 0, img.width(), img.width().min(img.height()))
                .to_image();
            let tile = imageops::resize(&frame, TILE, TILE, imageops::FilterType::Nearest);
            a.insert_tile(
                &format!(
                    "{}/{}",
                    path.parent()
                        .unwrap()
                        .file_name()
                        .unwrap()
                        .to_string_lossy(),
                    path.file_stem().unwrap().to_string_lossy()
                ),
                i as u32 + 1,
                &tile,
            );
        }
        let items: HashMap<u16, String> = serde_json::from_str(include_str!("../data/items.json"))?;
        for (id, name) in items {
            if let Ok(bytes) =
                std::fs::read(a.root.join("models/item").join(format!("{name}.json")))
            {
                let model: Value = serde_json::from_slice(&bytes)?;
                if let Some(texture) = model["textures"]["layer0"].as_str() {
                    a.item_textures.insert(id, texture.to_owned());
                }
                if let Some(display) = model["display"].get("firstperson") {
                    let r = vector(&display["rotation"]) * std::f32::consts::PI / 180.;
                    let t = vector(&display["translation"]) / 16.;
                    let s = if display.get("scale").is_some() {
                        vector(&display["scale"])
                    } else {
                        Vec3::ONE
                    };
                    a.item_firstperson.insert(
                        id,
                        Mat4::from_translation(t)
                            * Mat4::from_rotation_y(r.y)
                            * Mat4::from_rotation_x(r.x)
                            * Mat4::from_rotation_z(r.z)
                            * Mat4::from_scale(s),
                    );
                }
            }
        }
        fn visit(path: &Path, paths: &mut Vec<PathBuf>) -> Result<()> {
            for entry in std::fs::read_dir(path)? {
                let path = entry?.path();
                if path.is_dir() {
                    visit(&path, paths)?;
                } else if path.extension().is_some_and(|e| e == "png") {
                    paths.push(path);
                }
            }
            Ok(())
        }
        let directory = a.root.join("textures/entity");
        let mut paths = Vec::new();
        visit(&directory, &mut paths)?;
        paths.sort();
        let mut paths = paths
            .into_iter()
            .map(|path| {
                let name = path
                    .strip_prefix(&directory)
                    .unwrap()
                    .with_extension("")
                    .to_string_lossy()
                    .replace('\\', "/");
                (name, path)
            })
            .collect::<Vec<_>>();
        for (name, path) in [
            (
                "painting",
                "textures/painting/paintings_kristoffer_zetterstrand.png",
            ),
            ("particles", "textures/particle/particles.png"),
        ] {
            paths.push((name.into(), a.root.join(path)));
        }
        let (mut x, mut y, mut row) = (0, 256, 0);
        for (name, path) in paths {
            let image = image::open(&path)?.into_rgba8();
            if x + image.width() > ATLAS {
                x = 0;
                y += row;
                row = 0;
            }
            anyhow::ensure!(y + image.height() <= ATLAS, "entity texture atlas is full");
            imageops::replace(&mut a.atlas, &image, x as i64, y as i64);
            a.entity_textures
                .insert(name, [x, y, image.width(), image.height()]);
            x += image.width() + 2;
            row = row.max(image.height() + 2);
        }
        // Bake supported metadata once. No asset downloads or Java runtime are required.
        anyhow::ensure!(
            y + row < 1536,
            "Static textures overlap the player skin reserve"
        );
        for id in 1u16..198 {
            for meta in 0..16 {
                let state = id << 4 | meta;
                let quads = a.bake(state).unwrap_or_else(|_| {
                    a.missing_models += 1;
                    a.missing_cube()
                });
                a.models.insert(state, quads);
            }
        }
        Ok(a)
    }
    fn insert_tile(&mut self, name: &str, i: u32, img: &RgbaImage) {
        let columns = ATLAS / CELL;
        let x = i % columns * CELL;
        let y = i / columns * CELL;
        assert!(y + CELL <= ATLAS, "texture atlas capacity exceeded");
        // One texel border prevents cross-tile sampling.
        for dy in 0..CELL {
            for dx in 0..CELL {
                let p = img.get_pixel(dx.saturating_sub(1).min(15), dy.saturating_sub(1).min(15));
                self.atlas.put_pixel(x + dx, y + dy, *p);
            }
        }
        self.tiles.insert(name.to_owned(), (x + 1, y + 1));
    }
    fn uv(&self, texture: &str, u: f32, v: f32) -> [f32; 2] {
        let texture = texture.strip_prefix("minecraft:").unwrap_or(texture);
        let &(x, y) = self.tiles.get(texture).unwrap_or(&self.tiles["missing"]);
        [
            (x as f32 + u.clamp(0.01, 15.99)) / ATLAS as f32,
            (y as f32 + v.clamp(0.01, 15.99)) / ATLAS as f32,
        ]
    }
    fn raw_model(&mut self, name: &str, depth: usize) -> Result<Value> {
        anyhow::ensure!(depth < 24, "model parent cycle");
        let name = name.strip_prefix("minecraft:").unwrap_or(name);
        let name = if name.starts_with("block/") {
            name.to_owned()
        } else {
            format!("block/{name}")
        };
        if let Some(v) = self.raw.get(&name) {
            return Ok(v.clone());
        }
        let path = self.root.join("models").join(format!("{name}.json"));
        let v: Value = serde_json::from_slice(
            &std::fs::read(&path).with_context(|| format!("Model {}", path.display()))?,
        )?;
        let mut result = if let Some(parent) = v["parent"].as_str() {
            self.raw_model(parent, depth + 1)?
        } else {
            serde_json::json!({})
        };
        if let Some(textures) = v["textures"].as_object() {
            if !result["textures"].is_object() {
                result["textures"] = serde_json::json!({});
            }
            for (k, val) in textures {
                result["textures"][k] = val.clone();
            }
        }
        if let Some(elements) = v.get("elements") {
            result["elements"] = elements.clone();
        }
        self.raw.insert(name, result.clone());
        Ok(result)
    }
    fn reference(&self, state: u16) -> Result<Value> {
        let id = state >> 4;
        let m = (state & 15) as usize;
        let base = self
            .registry
            .get(&id.to_string())
            .context("unknown block ID")?;
        let wood = ["oak", "spruce", "birch", "jungle", "acacia", "dark_oak"];
        let colors = [
            "white",
            "orange",
            "magenta",
            "light_blue",
            "yellow",
            "lime",
            "pink",
            "gray",
            "silver",
            "cyan",
            "purple",
            "blue",
            "brown",
            "green",
            "red",
            "black",
        ];
        let mut props = HashMap::<&str, String>::new();
        let name = match id {
            1 => [
                "stone",
                "granite",
                "smooth_granite",
                "diorite",
                "smooth_diorite",
                "andesite",
                "smooth_andesite",
            ][m.min(6)]
            .to_owned(),
            2 => {
                props.insert("snowy", "false".into());
                "grass".into()
            }
            3 => ["dirt", "coarse_dirt", "podzol"][m.min(2)].into(),
            5 | 6 => format!(
                "{}_{}",
                wood[m.min(5)],
                if id == 5 { "planks" } else { "sapling" }
            ),
            8 | 9 => return Ok(serde_json::json!({"model":"__water"})),
            10 | 11 => return Ok(serde_json::json!({"model":"__lava"})),
            12 => if m & 1 == 0 { "sand" } else { "red_sand" }.into(),
            17 | 162 => {
                props.insert("axis", ["y", "x", "z", "none"][m / 4].into());
                format!(
                    "{}_log",
                    wood[((m & 3) + if id == 162 { 4 } else { 0 }).min(5)]
                )
            }
            18 | 161 => format!(
                "{}_leaves",
                wood[((m & 3) + if id == 161 { 4 } else { 0 }).min(5)]
            ),
            19 => if m == 0 { "sponge" } else { "wet_sponge" }.into(),
            24 => ["sandstone", "chiseled_sandstone", "smooth_sandstone"][m.min(2)].into(),
            31 => ["dead_bush", "tall_grass", "fern"][m.min(2)].into(),
            35 | 95 | 159 | 160 | 171 => format!(
                "{}_{}",
                colors[m],
                match id {
                    35 => "wool",
                    95 => "stained_glass",
                    159 => "stained_hardened_clay",
                    160 => "stained_glass_pane",
                    _ => "carpet",
                }
            ),
            38 => [
                "poppy",
                "blue_orchid",
                "allium",
                "houstonia",
                "red_tulip",
                "orange_tulip",
                "white_tulip",
                "pink_tulip",
                "oxeye_daisy",
            ][m.min(8)]
            .into(),
            43 | 44 => {
                props.insert("half", if m & 8 == 0 { "bottom" } else { "top" }.into());
                format!(
                    "{}_{}",
                    [
                        "stone",
                        "sandstone",
                        "wood_old",
                        "cobblestone",
                        "brick",
                        "stone_brick",
                        "nether_brick",
                        "quartz"
                    ][m & 7],
                    if id == 43 { "double_slab" } else { "slab" }
                )
            }
            125 | 126 => {
                props.insert("half", if m & 8 == 0 { "bottom" } else { "top" }.into());
                format!(
                    "{}_{}",
                    wood[(m & 7).min(5)],
                    if id == 125 { "double_slab" } else { "slab" }
                )
            }
            98 => [
                "stonebrick",
                "mossy_stonebrick",
                "cracked_stonebrick",
                "chiseled_stonebrick",
            ][m.min(3)]
            .into(),
            155 => [
                "quartz_block",
                "chiseled_quartz_block",
                "quartz_column",
                "quartz_column",
                "quartz_column",
            ][m.min(4)]
            .into(),
            168 => ["prismarine", "prismarine_bricks", "dark_prismarine"][m.min(2)].into(),
            179 => [
                "red_sandstone",
                "chiseled_red_sandstone",
                "smooth_red_sandstone",
            ][m.min(2)]
            .into(),
            _ => base.clone(),
        };
        if matches!(
            id,
            53 | 67 | 108 | 109 | 114 | 128 | 134..=136 | 156 | 163 | 164 | 180
        ) {
            props.insert("facing", ["east", "west", "south", "north"][m & 3].into());
            props.insert("half", if m & 4 == 0 { "bottom" } else { "top" }.into());
            props.insert("shape", "straight".into());
        }
        if matches!(id, 23 | 54 | 61 | 62 | 65 | 68 | 130 | 146 | 158) {
            props.insert(
                "facing",
                ["down", "up", "north", "south", "west", "east"][m.min(5)].into(),
            );
        }
        let path = self.root.join("blockstates").join(format!("{name}.json"));
        if let Ok(bytes) = std::fs::read(path) {
            let state: Value = serde_json::from_slice(&bytes)?;
            let variants = state["variants"].as_object().context("no variants")?;
            let mut selected = variants.get("normal");
            let mut score = -10000;
            for (key, val) in variants {
                let mut s = 0;
                for pair in key.split(',') {
                    if let Some((k, v)) = pair.split_once('=') {
                        if let Some(wanted) = props.get(k) {
                            s += if wanted == v { 20 } else { -100 };
                        } else if matches!(
                            v,
                            "false" | "0" | "none" | "north" | "bottom" | "straight"
                        ) {
                            s += 1;
                        }
                    }
                }
                if s > score {
                    score = s;
                    selected = Some(val);
                }
            }
            let chosen = selected.context("empty variants")?;
            return Ok(chosen
                .as_array()
                .map(|a| a[0].clone())
                .unwrap_or_else(|| chosen.clone()));
        }
        Ok(serde_json::json!({"model":name}))
    }
    fn bake(&mut self, state: u16) -> Result<Vec<Quad>> {
        let reference = self.reference(state)?;
        let name = reference["model"].as_str().context("model name missing")?;
        if name == "__water" || name == "__lava" {
            return Ok(self.cube(
                if name == "__water" {
                    "blocks/water_still"
                } else {
                    "blocks/lava_still"
                },
                if name == "__water" {
                    [0.28, 0.43, 0.90]
                } else {
                    [1.0; 3]
                },
            ));
        }
        let model = self.raw_model(name, 0)?;
        let rotation =
            Mat3::from_rotation_y(-(reference["y"].as_f64().unwrap_or(0.0) as f32).to_radians())
                * Mat3::from_rotation_x(
                    -(reference["x"].as_f64().unwrap_or(0.0) as f32).to_radians(),
                );
        let mut quads = Vec::new();
        for element in model["elements"]
            .as_array()
            .context("model has no elements")?
        {
            let from = vector(&element["from"]) / 16.0;
            let to = vector(&element["to"]) / 16.0;
            for (face, normal, shade) in FACES {
                let Some(f) = element["faces"].get(face) else {
                    continue;
                };
                let mut texture = f["texture"].as_str().unwrap_or("missing");
                for _ in 0..16 {
                    if let Some(key) = texture.strip_prefix('#') {
                        texture = model["textures"][key].as_str().unwrap_or("missing");
                    } else {
                        break;
                    }
                }
                let positions = face_positions(face, from, to);
                let uv = if let Some(uv) = f["uv"].as_array() {
                    [
                        number(&uv[0]),
                        number(&uv[1]),
                        number(&uv[2]),
                        number(&uv[3]),
                    ]
                } else {
                    default_uv(face, from * 16.0, to * 16.0)
                };
                let coords = [
                    [uv[0], uv[1]],
                    [uv[0], uv[3]],
                    [uv[2], uv[3]],
                    [uv[2], uv[1]],
                ];
                let uv_rotation = f["rotation"].as_u64().unwrap_or(0) as usize / 90;
                let tint = if f.get("tintindex").is_some() {
                    if matches!(state >> 4, 18 | 161) {
                        [0.40, 0.67, 0.24]
                    } else {
                        [0.57, 0.74, 0.35]
                    }
                } else {
                    [1.0; 3]
                };
                let mut vertices = [Vertex::zeroed(); 4];
                for i in 0..4 {
                    let mut point = positions[i];
                    if element.get("rotation").is_some() {
                        let r = &element["rotation"];
                        let origin = vector(&r["origin"]) / 16.0;
                        let angle = number(&r["angle"]).to_radians();
                        let matrix = match r["axis"].as_str() {
                            Some("x") => Mat3::from_rotation_x(angle),
                            Some("y") => Mat3::from_rotation_y(angle),
                            _ => Mat3::from_rotation_z(angle),
                        };
                        point = matrix * (point - origin) + origin;
                    }
                    point = rotation * (point - Vec3::splat(0.5)) + Vec3::splat(0.5);
                    vertices[i] = Vertex {
                        position: point.to_array(),
                        uv: self.uv(
                            texture,
                            coords[(i + uv_rotation) % 4][0],
                            coords[(i + uv_rotation) % 4][1],
                        ),
                        color: tint.map(|c| c * shade),
                    };
                }
                let cull = f["cullface"]
                    .as_str()
                    .and_then(|s| FACES.iter().find(|(name, _, _)| *name == s))
                    .map(|(_, n, _)| {
                        (rotation * Vec3::new(n[0] as f32, n[1] as f32, n[2] as f32))
                            .round()
                            .as_ivec3()
                            .to_array()
                    });
                let _ = normal;
                quads.push(Quad { vertices, cull });
            }
        }
        Ok(quads)
    }
    fn cube(&self, texture: &str, tint: [f32; 3]) -> Vec<Quad> {
        FACES
            .iter()
            .map(|(face, n, shade)| {
                let pos = face_positions(face, Vec3::ZERO, Vec3::ONE);
                let coords = [[0., 0.], [0., 16.], [16., 16.], [16., 0.]];
                Quad {
                    vertices: std::array::from_fn(|i| Vertex {
                        position: pos[i].to_array(),
                        uv: self.uv(texture, coords[i][0], coords[i][1]),
                        color: tint.map(|c| c * shade),
                    }),
                    cull: Some(*n),
                }
            })
            .collect()
    }
    fn missing_cube(&self) -> Vec<Quad> {
        self.cube("missing", [1.0; 3])
    }
    pub fn inventory_mesh(
        &self,
        id: u16,
        meta: u16,
        rect: egui::Rect,
        texture: egui::TextureId,
    ) -> egui::Mesh {
        let mut mesh = egui::Mesh::with_texture(texture);
        if id < 256 {
            if let Some(quads) = self.models.get(&(id << 4 | meta.min(15))) {
                let rotation = Mat3::from_rotation_x(30_f32.to_radians())
                    * Mat3::from_rotation_y(-45_f32.to_radians());
                let mut faces = quads
                    .iter()
                    .map(|q| {
                        let points = q
                            .vertices
                            .map(|v| rotation * (Vec3::from_array(v.position) - Vec3::splat(0.5)));
                        (q, points, points.iter().map(|v| v.z).sum::<f32>())
                    })
                    .collect::<Vec<_>>();
                faces.sort_by(|a, b| a.2.total_cmp(&b.2));
                for (quad, points, _) in faces {
                    let base = mesh.vertices.len() as u32;
                    for (v, p) in quad.vertices.iter().zip(points) {
                        let color = v.color.map(|c| (c.clamp(0.0, 1.0) * 255.0) as u8);
                        mesh.vertices.push(egui::epaint::Vertex {
                            pos: rect.center() + egui::vec2(p.x, -p.y) * rect.width() * 0.62,
                            uv: egui::pos2(v.uv[0], v.uv[1]),
                            color: egui::Color32::from_rgb(color[0], color[1], color[2]),
                        });
                    }
                    mesh.indices
                        .extend([base, base + 1, base + 2, base, base + 2, base + 3]);
                }
                return mesh;
            }
        }
        let texture_name = if id == 263 && meta == 1 {
            "items/charcoal"
        } else {
            self.item_textures
                .get(&id)
                .map(String::as_str)
                .unwrap_or("missing")
        };
        let a = self.uv(texture_name, 0.0, 0.0);
        let b = self.uv(texture_name, 16.0, 16.0);
        mesh.add_rect_with_uv(
            rect,
            egui::Rect::from_min_max(egui::pos2(a[0], a[1]), egui::pos2(b[0], b[1])),
            egui::Color32::WHITE,
        );
        mesh
    }
    pub fn entity_uv(&self, texture: &str, u: f32, v: f32, size: [f32; 2]) -> [f32; 2] {
        if let Some(slot) = texture
            .strip_prefix("skin/")
            .and_then(|s| s.parse::<u32>().ok())
            .filter(|s| *s < 256)
        {
            return [
                (slot % 32 * 64) as f32 / ATLAS as f32 + u / size[0] * 64. / ATLAS as f32,
                (1536 + slot / 32 * 64) as f32 / ATLAS as f32 + v / size[1] * 64. / ATLAS as f32,
            ];
        }
        let r = self
            .entity_textures
            .get(texture)
            .unwrap_or(&self.entity_textures["steve"]);
        [
            (r[0] as f32 + u / size[0] * r[2] as f32) / ATLAS as f32,
            (r[1] as f32 + v / size[1] * r[3] as f32) / ATLAS as f32,
        ]
    }
    pub fn block_vertices(&self, state: u16) -> Vec<Vertex> {
        self.models
            .get(&state)
            .map(|quads| {
                quads
                    .iter()
                    .flat_map(|q| [0, 1, 2, 0, 2, 3].map(|i| q.vertices[i]))
                    .collect()
            })
            .unwrap_or_default()
    }
    pub fn item_uv(&self, id: u16) -> [[f32; 2]; 4] {
        let name = self
            .item_textures
            .get(&id)
            .map(String::as_str)
            .unwrap_or("missing");
        [[0., 0.], [16., 0.], [16., 16.], [0., 16.]].map(|[u, v]| self.uv(name, u, v))
    }
    pub fn item_firstperson(&self, id: u16) -> Mat4 {
        self.item_firstperson
            .get(&id)
            .copied()
            .unwrap_or(Mat4::IDENTITY)
    }
    pub fn mesh(&self, world: &World, pos: ChunkPos) -> Vec<Vertex> {
        let Some(chunk) = world.chunks.get(&pos) else {
            return Vec::new();
        };
        let mut vertices = Vec::new();
        for (sy, section) in chunk.sections.iter().enumerate() {
            let Some(section) = section else {
                continue;
            };
            for (i, &state) in section.iter().enumerate() {
                if state == 0 {
                    continue;
                }
                let x = (i & 15) as i32 + pos.0 * 16;
                let y = (i / 256 + sy * 16) as i32;
                let z = ((i / 16) & 15) as i32 + pos.1 * 16;
                let Some(quads) = self.models.get(&state) else {
                    continue;
                };
                for quad in quads {
                    if let Some(n) = quad.cull {
                        let other = world.get(x + n[0], y + n[1], z + n[2]);
                        if opaque(other)
                            || (other >> 4 == state >> 4
                                && matches!(state >> 4, 8..=11 | 20 | 79 | 95))
                        {
                            continue;
                        }
                    }
                    for index in [0, 1, 2, 0, 2, 3] {
                        let mut v = quad.vertices[index];
                        v.position[0] += x as f32;
                        v.position[1] += y as f32;
                        v.position[2] += z as f32;
                        vertices.push(v);
                    }
                }
            }
        }
        vertices
    }
}
fn number(v: &Value) -> f32 {
    v.as_f64().unwrap_or(0.0) as f32
}
fn vector(v: &Value) -> Vec3 {
    Vec3::new(number(&v[0]), number(&v[1]), number(&v[2]))
}
fn face_positions(face: &str, a: Vec3, b: Vec3) -> [Vec3; 4] {
    let (x, y, z) = (a.x, a.y, a.z);
    let (xx, yy, zz) = (b.x, b.y, b.z);
    let p = match face {
        "down" => [[x, y, zz], [x, y, z], [xx, y, z], [xx, y, zz]],
        "up" => [[x, yy, z], [x, yy, zz], [xx, yy, zz], [xx, yy, z]],
        "north" => [[xx, yy, z], [xx, y, z], [x, y, z], [x, yy, z]],
        "south" => [[x, yy, zz], [x, y, zz], [xx, y, zz], [xx, yy, zz]],
        "west" => [[x, yy, z], [x, y, z], [x, y, zz], [x, yy, zz]],
        _ => [[xx, yy, zz], [xx, y, zz], [xx, y, z], [xx, yy, z]],
    };
    p.map(Vec3::from_array)
}
fn default_uv(face: &str, a: Vec3, b: Vec3) -> [f32; 4] {
    match face {
        "down" => [a.x, 16.0 - b.z, b.x, 16.0 - a.z],
        "up" => [a.x, a.z, b.x, b.z],
        "north" => [16.0 - b.x, 16.0 - b.y, 16.0 - a.x, 16.0 - a.y],
        "south" => [a.x, 16.0 - b.y, b.x, 16.0 - a.y],
        "west" => [a.z, 16.0 - b.y, b.z, 16.0 - a.y],
        _ => [16.0 - b.z, 16.0 - b.y, 16.0 - a.z, 16.0 - a.y],
    }
}
