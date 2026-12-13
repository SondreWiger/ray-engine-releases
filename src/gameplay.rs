//! Play-mode helpers: the player bumps into boxes, and scripts' on-screen text gets drawn.
use crate::math::Vec3;
use crate::scene::{Scene, Shape};
use crate::scripting::Runtime;
use eframe::egui;

/// Objects whose name starts with "~" can be walked through (trigger zones, decoration)
pub fn solid(name: &str) -> bool { !name.starts_with('~') }

pub fn collide_player(pos: &mut Vec3, scene: &Scene, eye: f32, radius: f32, vel_y: &mut f32, grounded: &mut bool) {
    for o in scene.objects.iter().filter(|o| o.active && !o.collectible && solid(&o.name)) {
        if !matches!(o.shape, Shape::Cuboid { .. }) { continue; } let Some((blo, bhi)) = o.bounds() else { continue }; let (center, size) = ((blo + bhi) * 0.5, bhi - blo);
        let h = size * 0.5;
        let (lo, hi) = (center - h, center + h);
        let (feet, head) = (pos.y - eye, pos.y + 0.15);
        let ox = (pos.x + radius).min(hi.x) - (pos.x - radius).max(lo.x);
        let oz = (pos.z + radius).min(hi.z) - (pos.z - radius).max(lo.z);
        let oy = head.min(hi.y) - feet.max(lo.y);
        if ox <= 0.0 || oy <= 0.0 || oz <= 0.0 { continue; }
        let up = hi.y - feet;
        if up <= 0.4 && *vel_y <= 0.5 {
            // small ledge or standing on top: step up
            pos.y += up;
            *vel_y = 0.0;
            *grounded = true;
        } else if ox < oz && ox < oy {
            pos.x += if pos.x < center.x { -ox } else { ox };
        } else if oz < oy {
            pos.z += if pos.z < center.z { -oz } else { oz };
        } else if pos.y > center.y {
            pos.y += up;
            if *vel_y < 0.0 { *vel_y = 0.0; }
            *grounded = true;
        } else {
            pos.y -= head - lo.y;
            if *vel_y > 0.0 { *vel_y = 0.0; }
        }
    }
}

pub fn draw_hud(ctx: &egui::Context, rt: &Runtime) {
    let (hint, msg) = rt.hud();
    if !hint.is_empty() {
        egui::Area::new(egui::Id::new("hud_hint")).anchor(egui::Align2::CENTER_BOTTOM, [0.0, -80.0])
            .interactable(false).show(ctx, |ui| {
                egui::Frame::window(ui.style()).show(ui, |ui| { ui.label(egui::RichText::new(hint).size(18.0)); });
            });
    }
    if let Some(m) = msg {
        egui::Area::new(egui::Id::new("hud_msg")).anchor(egui::Align2::CENTER_CENTER, [0.0, -90.0])
            .interactable(false).show(ctx, |ui| {
                egui::Frame::window(ui.style()).show(ui, |ui| {
                    ui.label(egui::RichText::new(m).size(34.0).strong().color(crate::ui::accent()));
                });
            });
    }
}
