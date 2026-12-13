//! Visual style: shading models ("shaders"), post-processing and presets.
use crate::camera::{Camera, Projection};
use crate::math::Vec3;
use crate::scene::{Object, Scene};
use eframe::egui;
use rayon::prelude::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, PartialEq, Default, Debug, Serialize, Deserialize)]
pub enum Shading { #[default] Realistic, Toon, Flat, Unlit }

impl Shading {
    pub const ALL: [Shading; 4] = [Shading::Realistic, Shading::Toon, Shading::Flat, Shading::Unlit];
    pub fn name(self) -> &'static str {
        match self {
            Shading::Realistic => "Realistic",
            Shading::Toon => "Toon / cel",
            Shading::Flat => "Soft flat",
            Shading::Unlit => "Unlit cartoon",
        }
    }
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Style {
    pub shading: Shading,
    pub toon_bands: u32,
    pub rim: f32,
    pub specular: f32,
    pub outline: u32,        // outline thickness in pixels, 0 = off
    pub outline_color: Vec3,
    pub outline_depth: f32,  // how big a depth jump counts as an edge
    pub pixel_size: u32,     // 1 = off, higher = chunky pixel art
    pub posterize: u32,      // 0 = off, else colour levels per channel
    pub saturation: f32,
    pub contrast: f32,
    pub brightness: f32,
    pub tint: Vec3,
    pub vignette: f32,
    pub fog: f32,            // fog density, 0 = off
    pub fog_from_sky: bool,
    pub fog_color: Vec3,
}

impl Default for Style {
    fn default() -> Self {
        Self {
            shading: Shading::Realistic, toon_bands: 3, rim: 0.0, specular: 1.0,
            outline: 0, outline_color: Vec3::new(0.08, 0.06, 0.1), outline_depth: 0.1,
            pixel_size: 1, posterize: 0,
            saturation: 1.0, contrast: 1.0, brightness: 1.0, tint: Vec3::new(1.0, 1.0, 1.0),
            vignette: 0.0, fog: 0.0, fog_from_sky: true, fog_color: Vec3::new(0.7, 0.75, 0.85),
        }
    }
}

pub const PRESETS: [&str; 7] = ["Realistic", "Cozy Toon", "Pixel Art", "Low-poly Flat", "Retro 16-bit", "Noir", "Dreamy"];

impl Style {
    pub fn preset(name: &str) -> Style {
        let mut s = Style::default();
        match name {
            "Cozy Toon" => {
                s.shading = Shading::Toon; s.toon_bands = 3; s.rim = 0.35; s.specular = 0.6;
                s.outline = 1; s.saturation = 1.15; s.contrast = 1.05;
                s.tint = Vec3::new(1.04, 1.0, 0.94); s.vignette = 0.25; s.fog = 0.01;
            }
            "Pixel Art" => {
                s.shading = Shading::Toon; s.toon_bands = 4; s.outline = 1; s.pixel_size = 4;
                s.posterize = 8; s.saturation = 1.2; s.contrast = 1.1; s.specular = 0.5;
            }
            "Low-poly Flat" => {
                s.shading = Shading::Flat; s.specular = 0.0; s.saturation = 1.1;
                s.tint = Vec3::new(1.0, 0.98, 0.95); s.vignette = 0.15;
            }
            "Retro 16-bit" => {
                s.shading = Shading::Toon; s.toon_bands = 3; s.pixel_size = 3; s.posterize = 5;
                s.outline = 1; s.saturation = 1.3;
            }
            "Noir" => {
                s.saturation = 0.0; s.contrast = 1.5; s.vignette = 0.6; s.fog = 0.03;
            }
            "Dreamy" => {
                s.saturation = 0.85; s.contrast = 0.9; s.brightness = 1.1;
                s.tint = Vec3::new(1.05, 0.97, 1.08); s.vignette = 0.35; s.fog = 0.04;
            }
            _ => {}
        }
        s
    }

    /// Diffuse light response, 0..1
    pub fn diffuse(&self, ndl: f32) -> f32 {
        match self.shading {
            Shading::Realistic => ndl.max(0.0),
            Shading::Toon => {
                if ndl <= 0.0 { return 0.0; }
                let b = self.toon_bands.max(1) as f32;
                ((ndl * b).floor() + 1.0).min(b) / b
            }
            Shading::Flat => (ndl * 0.5 + 0.5).max(0.0), // half-lambert: soft, no harsh dark side
            Shading::Unlit => 1.0,
        }
    }

    /// Specular highlight response
    pub fn spec(&self, s: f32) -> f32 {
        match self.shading {
            Shading::Realistic => s * self.specular,
            Shading::Toon => if s > 0.5 { self.specular } else { 0.0 },
            _ => 0.0,
        }
    }
}

/// Per-pixel buffers the renderer fills in; post-processing reads them.
pub struct GBuf {
    pub color: Vec<Vec3>,  // linear colour
    pub depth: Vec<f32>,   // distance along ray, f32::MAX for sky
    pub normal: Vec<Vec3>,
    pub id: Vec<u32>,      // which object, u32::MAX for sky
}

impl GBuf {
    pub fn new(n: usize) -> Self {
        Self { color: vec![Vec3::default(); n], depth: vec![f32::MAX; n],
               normal: vec![Vec3::default(); n], id: vec![u32::MAX; n] }
    }
}

fn lerp(a: Vec3, b: Vec3, t: f32) -> Vec3 { a * (1.0 - t) + b * t }

fn is_edge(s: &Style, g: &GBuf, w: usize, h: usize, x: usize, y: usize) -> bool {
    let r = s.outline as i32;
    if r == 0 { return false; }
    let i = y * w + x;
    let (d0, n0, id0) = (g.depth[i], g.normal[i], g.id[i]);
    if id0 == u32::MAX { return false; }
    for (dx, dy) in [(r, 0), (-r, 0), (0, r), (0, -r)] {
        let (nx, ny) = (x as i32 + dx, y as i32 + dy);
        if nx < 0 || ny < 0 || nx >= w as i32 || ny >= h as i32 { continue; }
        let j = ny as usize * w + nx as usize;
        if g.id[j] != id0 {
            if d0 <= g.depth[j] + 1e-3 { return true; } // outline goes on the nearer object
        } else {
            if g.depth[j] - d0 > s.outline_depth * d0 { return true; }
            if n0.dot(g.normal[j]) < 0.5 { return true; }
        }
    }
    false
}

/// Post-processing "shader": gamma, grading, posterize, outlines, vignette -> RGBA bytes
pub fn finish(s: &Style, g: &GBuf, w: usize, h: usize, out: &mut [u8]) {
    let levels = s.posterize;
    out.par_chunks_mut(w * 4).enumerate().for_each(|(y, row)| {
        for x in 0..w {
            let c = g.color[y * w + x];
            let mut d = Vec3::new(c.x.max(0.0).sqrt(), c.y.max(0.0).sqrt(), c.z.max(0.0).sqrt());
            d = Vec3::new(d.x * s.tint.x, d.y * s.tint.y, d.z * s.tint.z) * s.brightness;
            let l = d.x * 0.299 + d.y * 0.587 + d.z * 0.114;
            d = lerp(Vec3::new(l, l, l), d, s.saturation);
            d = (d - Vec3::new(0.5, 0.5, 0.5)) * s.contrast + Vec3::new(0.5, 0.5, 0.5);
            if levels > 1 {
                let k = (levels - 1) as f32;
                let q = |v: f32| (v.clamp(0.0, 1.0) * k).round() / k;
                d = Vec3::new(q(d.x), q(d.y), q(d.z));
            }
            if is_edge(s, g, w, h, x, y) { d = lerp(d, s.outline_color, 0.9); }
            if s.vignette > 0.0 {
                let u = x as f32 / w as f32 - 0.5;
                let v = y as f32 / h as f32 - 0.5;
                d = d * (1.0 - s.vignette * (u * u + v * v) * 1.8).max(0.0);
            }
            let px = &mut row[x * 4..x * 4 + 4];
            let f = |v: f32| (v.clamp(0.0, 1.0) * 255.0) as u8;
            px[0] = f(d.x); px[1] = f(d.y); px[2] = f(d.z); px[3] = 255;
        }
    });
}

// ---------- editor panel ----------
fn color_row(ui: &mut egui::Ui, label: &str, v: &mut Vec3) {
    ui.horizontal(|ui| {
        ui.label(label);
        let mut c = [v.x, v.y, v.z];
        if ui.color_edit_button_rgb(&mut c).changed() { *v = Vec3::new(c[0], c[1], c[2]); }
    });
}

/// Point on the ground the camera is looking at
pub fn ground_target(cam: &Camera) -> Vec3 {
    let f = cam.forward();
    let mut t = if f.y < -0.01 { cam.position + f * (-cam.position.y / f.y) }
                else { cam.position + cam.flat_forward() * 6.0 };
    t.y = 0.0;
    t
}

pub fn ui(ui: &mut egui::Ui, scene: &mut Scene, cam: &mut Camera) {
    ui.heading("Camera");
    let before = cam.projection;
    egui::ComboBox::from_label("view")
        .selected_text(cam.projection.name())
        .show_ui(ui, |ui| {
            for p in Projection::ALL { ui.selectable_value(&mut cam.projection, p, p.name()); }
        });
    if cam.projection != before {
        let saved = cam.projection;
        cam.projection = before;
        let target = ground_target(cam);
        cam.projection = saved;
        if cam.is_ortho() {
            cam.look_at(target, 40.0);
        } else {
            cam.pitch = -0.25;
            cam.position = target - cam.flat_forward() * 6.0 + Vec3::new(0.0, 2.0, 0.0);
        }
    }
    if cam.is_ortho() {
        ui.add(egui::Slider::new(&mut cam.ortho_size, 2.0..=40.0).text("zoom"));
        ui.horizontal(|ui| {
            let mut turn = 0.0;
            if ui.button("Rotate left").clicked() { turn = -std::f32::consts::FRAC_PI_2; }
            if ui.button("Rotate right").clicked() { turn = std::f32::consts::FRAC_PI_2; }
            if turn != 0.0 {
                let target = ground_target(cam);
                cam.yaw += turn;
                cam.look_at(target, 40.0);
            }
        });
    }
    if ui.button("+ Box").clicked() {
        let p = ground_target(cam) + Vec3::new(0.0, 0.5, 0.0);
        scene.objects.push(Object::cuboid("Box", p, Vec3::new(1.0, 1.0, 1.0), Vec3::new(0.7, 0.5, 0.3)));
    }

    ui.separator();
    ui.heading("Style");
    ui.label("Presets:");
    ui.horizontal_wrapped(|ui| {
        for name in PRESETS {
            if ui.button(name).clicked() { scene.style = Style::preset(name); }
        }
    });
    let s = &mut scene.style;
    egui::ComboBox::from_label("shading")
        .selected_text(s.shading.name())
        .show_ui(ui, |ui| {
            for m in Shading::ALL { ui.selectable_value(&mut s.shading, m, m.name()); }
        });
    if s.shading == Shading::Toon {
        ui.add(egui::Slider::new(&mut s.toon_bands, 1..=8).text("toon bands"));
    }
    ui.add(egui::Slider::new(&mut s.rim, 0.0..=1.0).text("rim light"));
    ui.add(egui::Slider::new(&mut s.specular, 0.0..=2.0).text("shine"));
    ui.add(egui::Slider::new(&mut s.outline, 0..=4).text("outline px"));
    if s.outline > 0 {
        color_row(ui, "outline colour", &mut s.outline_color);
        ui.add(egui::Slider::new(&mut s.outline_depth, 0.01..=1.0).text("edge sensitivity"));
    }
    ui.add(egui::Slider::new(&mut s.pixel_size, 1..=10).text("pixel size"));
    ui.add(egui::Slider::new(&mut s.posterize, 0..=16).text("posterize"));
    ui.add(egui::Slider::new(&mut s.saturation, 0.0..=2.0).text("saturation"));
    ui.add(egui::Slider::new(&mut s.contrast, 0.5..=2.0).text("contrast"));
    ui.add(egui::Slider::new(&mut s.brightness, 0.5..=2.0).text("brightness"));
    color_row(ui, "tint", &mut s.tint);
    ui.add(egui::Slider::new(&mut s.vignette, 0.0..=1.0).text("vignette"));
    ui.add(egui::Slider::new(&mut s.fog, 0.0..=0.2).text("fog"));
    if s.fog > 0.0 {
        ui.checkbox(&mut s.fog_from_sky, "fog uses sky colour");
        if !s.fog_from_sky { color_row(ui, "fog colour", &mut s.fog_color); }
    }
}
