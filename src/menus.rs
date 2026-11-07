//! Minecraft 1.8.9 bitmap font, widget sprites and menu coordinates.
use anyhow::Result;
use egui::{Color32, Context, Pos2, Rect, TextureHandle, Vec2};
use glam::{Mat3, Vec3};
use std::path::Path;

#[derive(Clone, Copy, PartialEq)]
pub enum Screen {
    Main,
    Pause,
    Multiplayer,
    Options,
    Controls,
    Video,
    Accounts,
    Singleplayer,
    Connecting,
    Disconnected,
}
pub struct Menus {
    widgets: TextureHandle,
    logo: TextureHandle,
    dirt: TextureHandle,
    font: TextureHandle,
    widths: [f32; 256],
    faces: Vec<TextureHandle>,
    splash: String,
}
fn load(ctx: &Context, path: &Path, blur: bool) -> Result<TextureHandle> {
    let mut image = image::open(path)?.into_rgba8();
    if blur {
        image = image::imageops::blur(&image, 3.0);
    }
    let color = egui::ColorImage::from_rgba_unmultiplied(
        [image.width() as usize, image.height() as usize],
        image.as_raw(),
    );
    let mut options = if blur {
        egui::TextureOptions::LINEAR
    } else {
        egui::TextureOptions::NEAREST
    };
    if path
        .file_name()
        .is_some_and(|n| n == "options_background.png")
    {
        options.wrap_mode = egui::TextureWrapMode::Repeat;
    }
    Ok(ctx.load_texture(path.to_string_lossy(), color, options))
}
impl Menus {
    pub fn load(ctx: &Context, root: &Path) -> Result<Self> {
        let root = if root.join("minecraft").is_dir() {
            root.join("minecraft")
        } else {
            root.to_path_buf()
        };
        let image = image::open(root.join("textures/font/ascii.png"))?.into_rgba8();
        let cell = image.width() / 16;
        let widths = std::array::from_fn(|i| {
            if i == 32 {
                4.0
            } else {
                let mut right = 0;
                for x in 0..cell {
                    if (0..cell).any(|y| {
                        image.get_pixel(i as u32 % 16 * cell + x, i as u32 / 16 * cell + y)[3] > 16
                    }) {
                        right = x + 1;
                    }
                }
                right as f32 * 8.0 / cell as f32 + 1.0
            }
        });
        let mut faces = Vec::new();
        for i in 0..6 {
            faces.push(load(
                ctx,
                &root.join(format!("textures/gui/title/background/panorama_{i}.png")),
                true,
            )?);
        }
        Ok(Self {
            widgets: load(ctx, &root.join("textures/gui/widgets.png"), false)?,
            logo: load(ctx, &root.join("textures/gui/title/minecraft.png"), false)?,
            dirt: load(
                ctx,
                &root.join("textures/gui/options_background.png"),
                false,
            )?,
            font: load(ctx, &root.join("textures/font/ascii.png"), false)?,
            widths,
            faces,
            splash: {
                use rand::seq::SliceRandom;
                let text = std::fs::read_to_string(root.join("texts/splashes.txt"))?;
                text.lines()
                    .map(|s| s.trim().trim_start_matches('\u{feff}'))
                    .filter(|s| !s.is_empty() && s.is_ascii())
                    .collect::<Vec<_>>()
                    .choose(&mut rand::thread_rng())
                    .copied()
                    .unwrap_or("Minecraft!")
                    .to_owned()
            },
        })
    }
    pub fn canvas<'a>(&'a self, ctx: &'a Context) -> Canvas<'a> {
        let rect = ctx.screen_rect();
        let scale = (rect.width() / 320.0)
            .min(rect.height() / 240.0)
            .floor()
            .max(1.0);
        Canvas {
            menus: self,
            ctx,
            scale,
            size: rect.size() / scale,
            painter: ctx.layer_painter(egui::LayerId::new(
                egui::Order::Middle,
                "minecraft-menu".into(),
            )),
        }
    }
}
pub struct Canvas<'a> {
    menus: &'a Menus,
    ctx: &'a Context,
    pub scale: f32,
    pub size: Vec2,
    painter: egui::Painter,
}
impl Canvas<'_> {
    pub fn background(&self, panorama: bool, pause: bool) {
        let screen = self.ctx.screen_rect();
        if pause {
            self.painter
                .rect_filled(screen, 0.0, Color32::from_black_alpha(150));
            return;
        }
        if !panorama {
            let mut mesh = egui::Mesh::with_texture(self.menus.dirt.id());
            mesh.add_rect_with_uv(
                screen,
                Rect::from_min_max(
                    Pos2::ZERO,
                    egui::pos2(self.size.x / 32.0, self.size.y / 32.0),
                ),
                Color32::from_gray(64),
            );
            self.painter.add(mesh);
            return;
        }
        let rotation =
            Mat3::from_rotation_y((self.ctx.input(|i| i.time) as f32 * 0.02).sin() * 0.15)
                * Mat3::from_rotation_x(25_f32.to_radians());
        let mut meshes = (0..6)
            .map(|i| egui::Mesh::with_texture(self.menus.faces[i].id()))
            .collect::<Vec<_>>();
        let (cols, rows) = (96, 54);
        let aspect = screen.width() / screen.height();
        for y in 0..rows {
            for x in 0..cols {
                let ray = |xx: f32, yy: f32| {
                    rotation
                        * Vec3::new(
                            (xx / cols as f32 - 0.5) * 2.0 * aspect,
                            (0.5 - yy / rows as f32) * 2.0,
                            1.0,
                        )
                };
                let center = ray(x as f32 + 0.5, y as f32 + 0.5);
                let abs = center.abs();
                let face = if abs.z >= abs.x && abs.z >= abs.y {
                    if center.z > 0.0 {
                        0
                    } else {
                        2
                    }
                } else if abs.x >= abs.y {
                    if center.x > 0.0 {
                        1
                    } else {
                        3
                    }
                } else if center.y > 0.0 {
                    4
                } else {
                    5
                };
                let mesh = &mut meshes[face];
                let base = mesh.vertices.len() as u32;
                for (dx, dy) in [(0., 0.), (0., 1.), (1., 1.), (1., 0.)] {
                    let xx = x as f32 + dx;
                    let yy = y as f32 + dy;
                    let d = ray(xx, yy);
                    let (u, v, div) = match face {
                        0 => (d.x, -d.y, d.z),
                        1 => (-d.z, -d.y, d.x),
                        2 => (-d.x, -d.y, -d.z),
                        3 => (d.z, -d.y, -d.x),
                        4 => (d.x, d.z, d.y),
                        _ => (d.x, -d.z, -d.y),
                    };
                    mesh.vertices.push(egui::epaint::Vertex {
                        pos: screen.min
                            + egui::vec2(
                                xx / cols as f32 * screen.width(),
                                yy / rows as f32 * screen.height(),
                            ),
                        uv: egui::pos2(
                            (u / div * 0.5 + 0.5).clamp(0., 1.),
                            (v / div * 0.5 + 0.5).clamp(0., 1.),
                        ),
                        color: Color32::WHITE,
                    });
                }
                mesh.indices
                    .extend([base, base + 1, base + 2, base, base + 2, base + 3]);
            }
        }
        for mesh in meshes {
            self.painter.add(mesh);
        }
        self.painter
            .rect_filled(screen, 0.0, Color32::from_white_alpha(25));
    }
    fn sprite(&self, texture: &TextureHandle, rect: [f32; 4], uv: [f32; 4], color: Color32) {
        let [x, y, w, h] = rect;
        let size = texture.size_vec2();
        self.painter.image(
            texture.id(),
            Rect::from_min_size(egui::pos2(x, y) * self.scale, egui::vec2(w, h) * self.scale),
            Rect::from_min_max(
                egui::pos2(uv[0] / size.x, uv[1] / size.y),
                egui::pos2(uv[2] / size.x, uv[3] / size.y),
            ),
            color,
        );
    }
    pub fn text_width(&self, text: &str) -> f32 {
        text.chars()
            .map(|c| self.menus.widths[(c as usize).min(255)])
            .sum()
    }
    pub fn text(&self, text: &str, x: f32, y: f32, color: Color32, shadow: bool) {
        if shadow {
            self.text(
                text,
                x + 1.,
                y + 1.,
                Color32::from_rgb(color.r() / 4, color.g() / 4, color.b() / 4),
                false,
            );
        }
        let mut cursor = x;
        for c in text.chars() {
            let code = (c as usize).min(255);
            let w = self.menus.widths[code];
            if c != ' ' {
                let u = (code % 16) as f32 * 8.;
                let v = (code / 16) as f32 * 8.;
                self.sprite(
                    &self.menus.font,
                    [cursor, y, 8., 8.],
                    [u, v, u + 8., v + 8.],
                    color,
                );
            }
            cursor += w;
        }
    }
    pub fn centered(&self, text: &str, y: f32, color: Color32) {
        self.text(
            text,
            (self.size.x - self.text_width(text)) * 0.5,
            y,
            color,
            true,
        );
    }
    pub fn logo(&self) {
        let x = (self.size.x - 310.) * 0.5;
        self.sprite(
            &self.menus.logo,
            [x, 30., 155., 44.],
            [0., 0., 155., 44.],
            Color32::WHITE,
        );
        self.sprite(
            &self.menus.logo,
            [x + 155., 30., 155., 44.],
            [0., 45., 155., 89.],
            Color32::WHITE,
        );
        let text = &self.menus.splash;
        let width = self.text_width(text);
        let pulse = 1.8
            - (self.ctx.input(|i| i.time) as f32 * std::f32::consts::TAU)
                .sin()
                .abs()
                * 0.1;
        let scale = pulse * 100. / (width + 32.);
        let rotation = glam::Mat2::from_angle((-20_f32).to_radians());
        for (offset, color) in [(1.0, Color32::from_rgb(63, 63, 0)), (0.0, Color32::YELLOW)] {
            let mut mesh = egui::Mesh::with_texture(self.menus.font.id());
            let mut cursor = -width / 2.;
            for ch in text.chars() {
                let code = ch as usize;
                if ch != ' ' {
                    let u = (code % 16) as f32 * 8. / 128.;
                    let v = (code / 16) as f32 * 8. / 128.;
                    let uv = [
                        [u, v],
                        [u + 0.0625, v],
                        [u + 0.0625, v + 0.0625],
                        [u, v + 0.0625],
                    ];
                    let base = mesh.vertices.len() as u32;
                    for (i, p) in [
                        [cursor + offset, -8. + offset],
                        [cursor + 8. + offset, -8. + offset],
                        [cursor + 8. + offset, offset],
                        [cursor + offset, offset],
                    ]
                    .into_iter()
                    .enumerate()
                    {
                        let p = rotation * glam::Vec2::from_array(p) * scale;
                        mesh.vertices.push(egui::epaint::Vertex {
                            pos: egui::pos2(self.size.x / 2. + 90. + p.x, 70. + p.y) * self.scale,
                            uv: egui::pos2(uv[i][0], uv[i][1]),
                            color,
                        });
                    }
                    mesh.indices
                        .extend([base, base + 1, base + 2, base, base + 2, base + 3]);
                }
                cursor += self.menus.widths[code];
            }
            self.painter.add(mesh);
        }
    }
    pub fn button(&self, id: &str, text: &str, x: f32, y: f32, width: f32, enabled: bool) -> bool {
        let rect = Rect::from_min_size(
            egui::pos2(x, y) * self.scale,
            egui::vec2(width, 20.) * self.scale,
        );
        let response = egui::Area::new(egui::Id::new(id))
            .fixed_pos(rect.min)
            .order(egui::Order::Foreground)
            .show(self.ctx, |ui| {
                ui.allocate_exact_size(
                    rect.size(),
                    if enabled {
                        egui::Sense::click()
                    } else {
                        egui::Sense::hover()
                    },
                )
                .1
            })
            .inner;
        let row = if !enabled {
            46.
        } else if response.hovered() {
            86.
        } else {
            66.
        };
        self.sprite(
            &self.menus.widgets,
            [x, y, width / 2., 20.],
            [0., row, width / 2., row + 20.],
            Color32::WHITE,
        );
        self.sprite(
            &self.menus.widgets,
            [x + width / 2., y, width / 2., 20.],
            [200. - width / 2., row, 200., row + 20.],
            Color32::WHITE,
        );
        let color = if !enabled {
            Color32::from_gray(160)
        } else if response.hovered() {
            Color32::from_rgb(255, 255, 160)
        } else {
            Color32::from_gray(224)
        };
        self.text(
            text,
            x + (width - self.text_width(text)) * 0.5,
            y + 6.,
            color,
            true,
        );
        enabled && response.clicked()
    }
    pub fn slider(
        &self,
        id: &str,
        label: &str,
        x: f32,
        y: f32,
        width: f32,
        value: &mut f32,
    ) -> bool {
        let rect = Rect::from_min_size(
            egui::pos2(x, y) * self.scale,
            egui::vec2(width, 20.) * self.scale,
        );
        let response = egui::Area::new(egui::Id::new(id))
            .fixed_pos(rect.min)
            .order(egui::Order::Foreground)
            .show(self.ctx, |ui| {
                ui.allocate_exact_size(rect.size(), egui::Sense::click_and_drag())
                    .1
            })
            .inner;
        let old = *value;
        if response.dragged() || response.clicked() {
            if let Some(p) = response.interact_pointer_pos() {
                *value = ((p.x / self.scale - x - 4.) / (width - 8.)).clamp(0., 1.);
            }
        }
        self.sprite(
            &self.menus.widgets,
            [x, y, width / 2., 20.],
            [0., 46., width / 2., 66.],
            Color32::WHITE,
        );
        self.sprite(
            &self.menus.widgets,
            [x + width / 2., y, width / 2., 20.],
            [200. - width / 2., 46., 200., 66.],
            Color32::WHITE,
        );
        let handle = x + *value * (width - 8.);
        self.sprite(
            &self.menus.widgets,
            [handle, y, 4., 20.],
            [0., 66., 4., 86.],
            Color32::WHITE,
        );
        self.sprite(
            &self.menus.widgets,
            [handle + 4., y, 4., 20.],
            [196., 66., 200., 86.],
            Color32::WHITE,
        );
        self.text(
            label,
            x + (width - self.text_width(label)) * 0.5,
            y + 6.,
            Color32::from_gray(224),
            true,
        );
        old != *value
    }
    pub fn input(&self, id: &str, x: f32, y: f32, width: f32, text: &mut String) {
        egui::Area::new(egui::Id::new(id))
            .fixed_pos(egui::pos2(x, y) * self.scale)
            .order(egui::Order::Foreground)
            .show(self.ctx, |ui| {
                ui.add_sized(
                    egui::vec2(width, 20.) * self.scale,
                    egui::TextEdit::singleline(text)
                        .font(egui::FontId::monospace(9. * self.scale))
                        .text_color(Color32::WHITE),
                );
            });
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sensitivity_control_accepts_pointer_input_in_egui() {
        let ctx = Context::default();
        let menus = Menus::load(&ctx, Path::new("assets")).unwrap();
        let mut value = 0.5;
        let mut frame = |events: Vec<egui::Event>| {
            let _ = ctx.run(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(1280., 720.))),
                    events,
                    ..Default::default()
                },
                |ctx| {
                    menus.canvas(ctx).slider(
                        "test-sensitivity",
                        "Sensitivity",
                        50.,
                        50.,
                        150.,
                        &mut value,
                    );
                },
            );
        };
        frame(vec![]);
        let pos = egui::pos2(481.5, 180.);
        frame(vec![egui::Event::PointerMoved(pos)]);
        frame(vec![
            egui::Event::PointerMoved(pos),
            egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: Default::default(),
            },
        ]);
        frame(vec![egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: Default::default(),
        }]);
        assert!((value - 0.75).abs() < 0.001, "slider value was {value}");
    }
}
