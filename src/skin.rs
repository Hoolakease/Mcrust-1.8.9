//! Public Minecraft texture properties and bounded asynchronous skin loading.
use crate::entity::Profile;
use anyhow::{ensure, Context, Result};
use base64::Engine;
use image::RgbaImage;
use std::{
    collections::HashMap,
    io::{Cursor, Read},
    path::PathBuf,
    sync::{
        mpsc::{self, Receiver, SyncSender},
        Arc, Mutex,
    },
    time::Duration,
};
#[derive(Clone)]
pub struct Skin {
    pub texture: String,
    pub slim: bool,
}
pub struct Upload {
    pub uuid: [u8; 16],
    pub slot: u32,
    pub slim: bool,
    pub image: RgbaImage,
    hash: String,
}
struct Request {
    uuid: [u8; 16],
    slot: u32,
    hash: String,
    slim: bool,
}
pub struct Skins {
    sender: SyncSender<Request>,
    receiver: Receiver<Upload>,
    requested: HashMap<[u8; 16], (String, bool)>,
    ready: HashMap<[u8; 16], Skin>,
    next_slot: u32,
}
pub fn uuid(text: &str) -> Option<[u8; 16]> {
    let s = text.replace('-', "");
    if s.len() != 32 || !s.bytes().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let mut out = [0; 16];
    for (i, b) in out.iter_mut().enumerate() {
        *b = u8::from_str_radix(&s[i * 2..i * 2 + 2], 16).ok()?;
    }
    Some(out)
}
pub fn default_skin(uuid: [u8; 16]) -> Skin {
    let hash = uuid
        .as_chunks::<4>()
        .0
        .iter()
        .map(|c| u32::from_be_bytes(*c))
        .fold(0, |a, n| a ^ n);
    let slim = hash & 1 != 0;
    Skin {
        texture: if slim { "alex" } else { "steve" }.into(),
        slim,
    }
}
fn property(profile: &Profile) -> Result<(String, bool)> {
    let value = &profile
        .properties
        .iter()
        .find(|(k, _, _)| k == "textures")
        .context("No texture property")?
        .1;
    ensure!(value.len() < 65536, "texture property too large");
    let data = base64::engine::general_purpose::STANDARD.decode(value)?;
    let json: serde_json::Value = serde_json::from_slice(&data)?;
    let skin = &json["textures"]["SKIN"];
    let url = reqwest::Url::parse(skin["url"].as_str().context("No skin URL")?)?;
    ensure!(
        url.host_str() == Some("textures.minecraft.net")
            && matches!(url.scheme(), "http" | "https")
            && url.query().is_none()
            && url.port().is_none()
            && url.username().is_empty()
            && url.password().is_none(),
        "Untrusted skin URL"
    );
    let hash = url
        .path()
        .strip_prefix("/texture/")
        .context("Invalid skin path")?;
    ensure!(
        hash.len() == 64 && hash.bytes().all(|c| c.is_ascii_hexdigit()),
        "Invalid skin hash"
    );
    Ok((
        hash.to_ascii_lowercase(),
        skin["metadata"]["model"] == "slim",
    ))
}
impl Skins {
    pub fn new(cache: PathBuf) -> Self {
        let (sender, jobs) = mpsc::sync_channel::<Request>(128);
        let jobs = Arc::new(Mutex::new(jobs));
        let (tx, receiver) = mpsc::channel();
        for _ in 0..2 {
            let jobs = jobs.clone();
            let tx = tx.clone();
            let cache = cache.clone();
            std::thread::spawn(move || {
                let http = reqwest::blocking::Client::builder()
                    .timeout(Duration::from_secs(10))
                    .redirect(reqwest::redirect::Policy::none())
                    .build();
                let Ok(http) = http else {
                    return;
                };
                loop {
                    let job = { jobs.lock().unwrap().recv() };
                    let Ok(job) = job else {
                        break;
                    };
                    let result = (|| -> Result<RgbaImage> {
                        let cached = cache.join(format!("{}.png", job.hash));
                        let bytes =
                            if cached.is_file() && cached.metadata()?.len() < 2 * 1024 * 1024 {
                                std::fs::read(cached)?
                            } else {
                                let response = http
                                    .get(format!(
                                        "https://textures.minecraft.net/texture/{}",
                                        job.hash
                                    ))
                                    .send()?
                                    .error_for_status()?;
                                let mut bytes = Vec::new();
                                response.take(2 * 1024 * 1024 + 1).read_to_end(&mut bytes)?;
                                ensure!(bytes.len() <= 2 * 1024 * 1024, "skin image too large");
                                bytes
                            };
                        normalize(&bytes)
                    })();
                    if let Ok(image) = result {
                        let _ = tx.send(Upload {
                            uuid: job.uuid,
                            slot: job.slot,
                            slim: job.slim,
                            image,
                            hash: job.hash,
                        });
                    }
                }
            });
        }
        Self {
            sender,
            receiver,
            requested: HashMap::new(),
            ready: HashMap::new(),
            next_slot: 0,
        }
    }
    pub fn poll(&mut self, profiles: &HashMap<[u8; 16], Profile>) -> Vec<Upload> {
        for (uuid, profile) in profiles {
            if let Ok((hash, slim)) = property(profile) {
                if self.next_slot >= 256 || self.requested.get(uuid) == Some(&(hash.clone(), slim))
                {
                    continue;
                }
                let job = Request {
                    uuid: *uuid,
                    slot: self.next_slot,
                    hash: hash.clone(),
                    slim,
                };
                if self.sender.try_send(job).is_ok() {
                    self.next_slot += 1;
                    self.requested.insert(*uuid, (hash, slim));
                    self.ready.remove(uuid);
                }
            }
        }
        // A slower download for the previous profile must not replace the skin
        // selected by a later profile update or account switch.
        let uploads = self
            .receiver
            .try_iter()
            .filter(|u| self.requested.get(&u.uuid) == Some(&(u.hash.clone(), u.slim)))
            .collect::<Vec<_>>();
        for upload in &uploads {
            self.ready.insert(
                upload.uuid,
                Skin {
                    texture: format!("skin/{}", upload.slot),
                    slim: upload.slim,
                },
            );
        }
        uploads
    }
    pub fn get(&self, uuid: [u8; 16]) -> Skin {
        self.ready
            .get(&uuid)
            .cloned()
            .unwrap_or_else(|| default_skin(uuid))
    }
}
fn normalize(bytes: &[u8]) -> Result<RgbaImage> {
    let (w, h) = image::ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()?
        .into_dimensions()?;
    ensure!(
        (64..=512).contains(&w) && w.is_power_of_two() && (h == w || h == w / 2),
        "Unsupported skin dimensions"
    );
    let image = image::load_from_memory(bytes)?.into_rgba8();
    let legacy = h == w / 2;
    let original = image::imageops::resize(
        &image,
        64,
        if legacy { 32 } else { 64 },
        image::imageops::FilterType::Nearest,
    );
    let mut skin = RgbaImage::new(64, 64);
    image::imageops::replace(&mut skin, &original, 0, 0);
    if legacy {
        let mappings = [
            (24, 48, 20, 52, 4, 16, 8, 20),
            (28, 48, 24, 52, 8, 16, 12, 20),
            (20, 52, 16, 64, 8, 20, 12, 32),
            (24, 52, 20, 64, 4, 20, 8, 32),
            (28, 52, 24, 64, 0, 20, 4, 32),
            (32, 52, 28, 64, 12, 20, 16, 32),
            (40, 48, 36, 52, 44, 16, 48, 20),
            (44, 48, 40, 52, 48, 16, 52, 20),
            (36, 52, 32, 64, 48, 20, 52, 32),
            (40, 52, 36, 64, 44, 20, 48, 32),
            (44, 52, 40, 64, 40, 20, 44, 32),
            (48, 52, 44, 64, 52, 20, 56, 32),
        ];
        for (dx0, dy0, dx1, dy1, sx0, sy0, sx1, _sy1) in mappings {
            for y in 0..dy1 - dy0 {
                for x in 0..dx0 - dx1 {
                    skin.put_pixel(dx0 - 1 - x, dy0 + y, *original.get_pixel(sx0 + x, sy0 + y));
                }
            }
            let _ = sx1;
        }
    }
    set_opaque(&mut skin, [0, 0, 32, 16]);
    set_transparent(&mut skin, [32, 0, 64, 32]);
    set_opaque(&mut skin, [0, 16, 64, 32]);
    for rect in [
        [0, 32, 16, 48],
        [16, 32, 40, 48],
        [40, 32, 56, 48],
        [0, 48, 16, 64],
    ] {
        set_transparent(&mut skin, rect);
    }
    set_opaque(&mut skin, [16, 48, 48, 64]);
    set_transparent(&mut skin, [48, 48, 64, 64]);
    Ok(skin)
}
fn set_opaque(skin: &mut RgbaImage, rect: [u32; 4]) {
    for y in rect[1]..rect[3] {
        for x in rect[0]..rect[2] {
            skin.get_pixel_mut(x, y)[3] = 255;
        }
    }
}
fn set_transparent(skin: &mut RgbaImage, rect: [u32; 4]) {
    if !(rect[1]..rect[3]).any(|y| (rect[0]..rect[2]).any(|x| skin.get_pixel(x, y)[3] < 128)) {
        for y in rect[1]..rect[3] {
            for x in rect[0]..rect[2] {
                skin.get_pixel_mut(x, y)[3] = 0;
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn delayed_old_skin_does_not_replace_new_profile() {
        let (sender, _jobs) = mpsc::sync_channel(1);
        let (tx, receiver) = mpsc::channel();
        let id = [7; 16];
        let mut skins = Skins {
            sender,
            receiver,
            requested: HashMap::from([(id, ("new".into(), true))]),
            ready: HashMap::new(),
            next_slot: 2,
        };
        for (slot, hash, slim) in [(1, "new", true), (0, "old", false)] {
            tx.send(Upload {
                uuid: id,
                slot,
                slim,
                hash: hash.into(),
                image: RgbaImage::new(64, 64),
            })
            .unwrap();
        }
        let uploads = skins.poll(&HashMap::new());
        assert_eq!(uploads.len(), 1);
        assert_eq!(skins.get(id).texture, "skin/1");
        assert!(skins.get(id).slim);
    }
    #[test]
    fn legacy_alpha_regions_follow_imagebufferdownload_order() {
        let image = RgbaImage::from_pixel(64, 32, image::Rgba([100, 150, 200, 255]));
        let mut png = Cursor::new(Vec::new());
        image.write_to(&mut png, image::ImageFormat::Png).unwrap();
        let skin = normalize(png.get_ref()).unwrap();
        assert_eq!(skin.get_pixel(40, 20)[3], 255);
        assert_eq!(skin.get_pixel(40, 5)[3], 0);
        assert_eq!(skin.get_pixel(22, 56)[3], 255);
        assert_eq!(skin.get_pixel(50, 56)[3], 0);
    }
    #[test]
    fn skin_properties_only_allow_minecraft_texture_host() {
        let make = |url: &str| Profile {
            properties: vec![(
                "textures".into(),
                base64::engine::general_purpose::STANDARD
                    .encode(serde_json::json!({"textures":{"SKIN":{"url":url}}}).to_string()),
                None,
            )],
            ..Default::default()
        };
        let hash = "a".repeat(64);
        assert!(property(&make(&format!(
            "http://textures.minecraft.net/texture/{hash}"
        )))
        .is_ok());
        assert!(property(&make(&format!("http://localhost/texture/{hash}"))).is_err());
        assert!(property(&make(&format!(
            "https://textures.minecraft.net.evil.example/texture/{hash}"
        )))
        .is_err());
    }
    #[test]
    fn default_model_uses_java_uuid_hash_parity() {
        assert!(!default_skin([0; 16]).slim);
        let mut id = [0; 16];
        id[15] = 1;
        assert!(default_skin(id).slim);
    }
}
