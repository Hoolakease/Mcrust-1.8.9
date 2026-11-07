//! Original GUI sprites. Dynamic overlays, armor, effects and XP remain to port.
use crate::assets::Assets;
use anyhow::Result;
use egui::{Color32, Context, Painter, Pos2, Rect, TextureHandle, TextureId, Vec2};
use std::path::Path;

pub struct Hud {
    widgets: TextureHandle,
    icons: TextureHandle,
}
impl Hud {
    pub fn load(ctx: &Context, root: &Path) -> Result<Self> {
        let root = if root.join("minecraft").is_dir() {
            root.join("minecraft")
        } else {
            root.to_path_buf()
        };
        fn load(ctx: &Context, path: &Path) -> Result<TextureHandle> {
            let image = image::open(path)?.into_rgba8();
            let color = egui::ColorImage::from_rgba_unmultiplied(
                [image.width() as usize, image.height() as usize],
                image.as_raw(),
            );
            Ok(ctx.load_texture(path.to_string_lossy(), color, egui::TextureOptions::NEAREST))
        }
        Ok(Self {
            widgets: load(ctx, &root.join("textures/gui/widgets.png"))?,
            icons: load(ctx, &root.join("textures/gui/icons.png"))?,
        })
    }
    pub fn draw(&self, ctx: &Context, assets: &Assets, atlas: TextureId, bar: &Hotbar) {
        let painter = ctx.layer_painter(egui::LayerId::new(
            egui::Order::Background,
            egui::Id::new("hud"),
        ));
        let screen = ctx.screen_rect();
        let scale = 2.0;
        let left = screen.center().x - 91.0 * scale;
        let top = screen.bottom() - 22.0 * scale;
        sprite(
            &painter,
            &self.icons,
            screen.center() - Vec2::splat(7.0 * scale),
            [0., 0., 16., 16.],
            scale,
        );
        sprite(
            &painter,
            &self.widgets,
            egui::pos2(left, top),
            [0., 0., 182., 22.],
            scale,
        );
        sprite(
            &painter,
            &self.widgets,
            egui::pos2(
                left - scale + bar.selected as f32 * 20.0 * scale,
                top - scale,
            ),
            [0., 22., 24., 22.],
            scale,
        );
        if bar.survival {
            for i in 0..10 {
                let heart = egui::pos2(left + i as f32 * 8.0 * scale, top - 17.0 * scale);
                sprite(&painter, &self.icons, heart, [16., 0., 9., 9.], scale);
                let health = (bar.health - i as f32 * 2.0).clamp(0.0, 2.0);
                if health > 0.0 {
                    sprite(
                        &painter,
                        &self.icons,
                        heart,
                        [if health > 1.0 { 52. } else { 61. }, 0., 9., 9.],
                        scale,
                    );
                }
                let food = egui::pos2(
                    left + 182.0 * scale - (i as f32 * 8.0 + 9.0) * scale,
                    top - 17.0 * scale,
                );
                sprite(&painter, &self.icons, food, [16., 27., 9., 9.], scale);
                let amount = bar.food - i * 2;
                if amount > 0 {
                    sprite(
                        &painter,
                        &self.icons,
                        food,
                        [if amount > 1 { 52. } else { 61. }, 27., 9., 9.],
                        scale,
                    );
                }
            }
        }
        for (i, slot) in bar.slots.iter().enumerate() {
            if let Some((id, meta, count)) = *slot {
                let corner = egui::pos2(left + (3.0 + i as f32 * 20.0) * scale, top + 3.0 * scale);
                let rect = Rect::from_min_size(corner, Vec2::splat(16.0 * scale));
                painter.add(egui::Shape::mesh(
                    assets.inventory_mesh(id, meta, rect, atlas),
                ));
                if count > 1 {
                    let pos = rect.right_bottom();
                    let text = count.to_string();
                    let font = egui::FontId::monospace(14.0);
                    painter.text(
                        pos + Vec2::splat(1.0),
                        egui::Align2::RIGHT_BOTTOM,
                        &text,
                        font.clone(),
                        Color32::BLACK,
                    );
                    painter.text(pos, egui::Align2::RIGHT_BOTTOM, text, font, Color32::WHITE);
                }
            }
        }
    }
}
pub struct Hotbar {
    pub selected: usize,
    pub health: f32,
    pub food: i32,
    pub survival: bool,
    pub slots: [Option<(u16, u16, u8)>; 9],
}
fn sprite(painter: &Painter, texture: &TextureHandle, pos: Pos2, region: [f32; 4], scale: f32) {
    let [x, y, w, h] = region;
    let size = texture.size_vec2();
    painter.image(
        texture.id(),
        Rect::from_min_size(pos, egui::vec2(w, h) * scale),
        Rect::from_min_max(
            egui::pos2(x / size.x, y / size.y),
            egui::pos2((x + w) / size.x, (y + h) / size.y),
        ),
        Color32::WHITE,
    );
}
