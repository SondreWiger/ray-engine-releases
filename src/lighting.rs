use crate::camera::Camera;
use crate::math::Vec3;
use eframe::egui;
use serde::{Deserialize, Serialize};

#[derive(Clone, Serialize, Deserialize)]
pub struct PanelLight {
    pub center: Vec3,
    pub normal: Vec3,
    pub width: f32,
    pub height: f32,
    pub color: Vec3,
    pub intensity: f32,
    pub two_sided: bool,
}

impl PanelLight {
    pub fn basis(&self) -> (Vec3, Vec3, Vec3) {
        let n = self.normal.normalize();
        let a = if n.y.abs() < 0.9 { Vec3::new(0.0, 1.0, 0.0) } else { Vec3::new(1.0, 0.0, 0.0) };
        let u = a.cross(n).normalize();
        (n, u, n.cross(u))
    }
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Environment {
    pub ambient: f32,
    pub dynamic_sky: bool,
    pub sky_color: Vec3,
    pub ground_color: Vec3,
    pub ao_samples: u32,
    pub ao_radius: f32,
    pub ao_strength: f32,
    pub exposure: f32,
    pub sun_on: bool,
    pub sun_elevation: f32,
    pub sun_azimuth: f32,
    pub sun_intensity: f32,
    pub sun_color: Vec3,
    pub day_cycle: bool,
    pub cycle_speed: f32,
    pub panel_samples: u32,
    pub panels: Vec<PanelLight>,
}

impl Default for Environment {
    fn default() -> Self {
        Self {
            ambient: 0.35, dynamic_sky: true,
            sky_color: Vec3::new(0.55, 0.7, 1.0), ground_color: Vec3::new(0.35, 0.3, 0.25),
            ao_samples: 3, ao_radius: 1.0, ao_strength: 0.8, exposure: 1.0,
            sun_on: true, sun_elevation: 50.0, sun_azimuth: 30.0, sun_intensity: 1.0,
            sun_color: Vec3::new(1.0, 0.95, 0.85), day_cycle: false, cycle_speed: 10.0,
            panel_samples: 4, panels: Vec::new(),
        }
    }
}

pub fn lerp(a: Vec3, b: Vec3, t: f32) -> Vec3 { a * (1.0 - t) + b * t }
fn smooth(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

impl Environment {
    pub fn sun_dir(&self) -> Vec3 {
        let (el, az) = (self.sun_elevation.to_radians(), self.sun_azimuth.to_radians());
        Vec3::new(el.cos() * az.sin(), el.sin(), -el.cos() * az.cos())
    }

    pub fn sun_visibility(&self) -> f32 { smooth(-0.05, 0.08, self.sun_dir().y) }

    pub fn sky(&self, d: Vec3, with_sun: bool) -> Vec3 {
        let (zenith, horizon) = if self.dynamic_sky {
            let s = self.sun_dir().y;
            let day = smooth(-0.15, 0.25, s);
            let dusk = (1.0 - (s.abs() * 4.0).min(1.0)) * smooth(-0.3, 0.0, s);
            let z = lerp(Vec3::new(0.01, 0.015, 0.04), Vec3::new(0.25, 0.5, 1.0), day);
            let h = lerp(lerp(Vec3::new(0.02, 0.03, 0.07), Vec3::new(0.8, 0.88, 1.0), day),
                         Vec3::new(1.0, 0.45, 0.15), dusk * 0.8);
            (z, h)
        } else {
            (self.sky_color, self.sky_color * 0.6 + Vec3::new(0.4, 0.4, 0.4))
        };
        let mut c = if d.y >= 0.0 {
            lerp(horizon, zenith, d.y.sqrt())
        } else {
            lerp(horizon, self.ground_color * 0.5, (-d.y * 4.0).min(1.0))
        };
        if with_sun && self.sun_on {
            let cs = d.dot(self.sun_dir()).max(0.0);
            let glow = cs.powf(800.0) * 20.0 + cs.powf(30.0) * 0.3;
            c = c + self.sun_color * (glow * self.sun_intensity * self.sun_visibility());
        }
        c
    }

    pub fn ambient_at(&self, n: Vec3) -> Vec3 {
        let sky = if self.dynamic_sky { self.sky(Vec3::new(0.0, 1.0, 0.0), false) } else { self.sky_color };
        lerp(self.ground_color, sky, n.y * 0.5 + 0.5) * self.ambient
    }
}

fn color_row(ui: &mut egui::Ui, label: &str, v: &mut Vec3) {
    ui.horizontal(|ui| {
        ui.label(label);
        let mut c = [v.x, v.y, v.z];
        if ui.color_edit_button_rgb(&mut c).changed() { *v = Vec3::new(c[0], c[1], c[2]); }
    });
}

fn vec_row(ui: &mut egui::Ui, label: &str, v: &mut Vec3) -> bool {
    ui.horizontal(|ui| {
        ui.label(label);
        let a = ui.add(egui::DragValue::new(&mut v.x).speed(0.05).prefix("x ")).changed();
        let b = ui.add(egui::DragValue::new(&mut v.y).speed(0.05).prefix("y ")).changed();
        let c = ui.add(egui::DragValue::new(&mut v.z).speed(0.05).prefix("z ")).changed();
        a || b || c
    }).inner
}

pub fn ui(ui: &mut egui::Ui, env: &mut Environment, cam: &Camera) {
    ui.heading("Environment");
    ui.add(egui::Slider::new(&mut env.ambient, 0.0..=2.0).text("ambient sky light"));
    ui.checkbox(&mut env.dynamic_sky, "sky colour follows sun");
    if !env.dynamic_sky { color_row(ui, "sky colour", &mut env.sky_color); }
    color_row(ui, "ground bounce", &mut env.ground_color);
    ui.add(egui::Slider::new(&mut env.ao_samples, 0..=16).text("AO samples"));
    ui.add(egui::Slider::new(&mut env.ao_radius, 0.1..=5.0).text("AO radius"));
    ui.add(egui::Slider::new(&mut env.ao_strength, 0.0..=1.0).text("AO strength"));
    ui.add(egui::Slider::new(&mut env.exposure, 0.2..=4.0).text("exposure"));

    ui.separator();
    ui.heading("Sun");
    ui.checkbox(&mut env.sun_on, "sun enabled");
    ui.add(egui::Slider::new(&mut env.sun_elevation, -90.0..=270.0).text("sun angle"));
    ui.add(egui::Slider::new(&mut env.sun_azimuth, 0.0..=360.0).text("direction"));
    ui.add(egui::Slider::new(&mut env.sun_intensity, 0.0..=5.0).text("intensity"));
    color_row(ui, "sun colour", &mut env.sun_color);
    ui.horizontal_wrapped(|ui| {
        if ui.button("Sunrise").clicked() { env.sun_elevation = 5.0; }
        if ui.button("Noon").clicked() { env.sun_elevation = 80.0; }
        if ui.button("Sunset").clicked() { env.sun_elevation = 175.0; }
        if ui.button("Night").clicked() { env.sun_elevation = -40.0; }
    });
    if ui.button("Point sun where camera looks").clicked() {
        let f = cam.forward();
        env.sun_elevation = f.y.asin().to_degrees();
        env.sun_azimuth = f.x.atan2(-f.z).to_degrees().rem_euclid(360.0);
    }
    ui.checkbox(&mut env.day_cycle, "animate day/night");
    if env.day_cycle {
        ui.add(egui::Slider::new(&mut env.cycle_speed, 1.0..=90.0).text("degrees/sec"));
        let dt = ui.input(|i| i.stable_dt);
        env.sun_elevation += env.cycle_speed * dt;
        if env.sun_elevation > 270.0 { env.sun_elevation -= 360.0; }
    }

    ui.separator();
    ui.heading("Panel lights");
    ui.add(egui::Slider::new(&mut env.panel_samples, 1..=16).text("soft shadow samples"));
    let mut remove = None;
    for (i, p) in env.panels.iter_mut().enumerate() {
        ui.push_id(("panel", i), |ui| {
            ui.horizontal(|ui| {
                ui.label(format!("Panel {}", i + 1));
                if ui.small_button("remove").clicked() { remove = Some(i); }
            });
            vec_row(ui, "pos", &mut p.center);
            if vec_row(ui, "facing", &mut p.normal) && p.normal.length() < 1e-4 {
                p.normal = Vec3::new(0.0, -1.0, 0.0);
            }
            ui.horizontal(|ui| {
                ui.label("size");
                ui.add(egui::DragValue::new(&mut p.width).speed(0.05).range(0.05..=50.0));
                ui.add(egui::DragValue::new(&mut p.height).speed(0.05).range(0.05..=50.0));
            });
            color_row(ui, "colour", &mut p.color);
            ui.add(egui::Slider::new(&mut p.intensity, 0.0..=20.0).text("intensity"));
            ui.checkbox(&mut p.two_sided, "shines both ways");
        });
    }
    if let Some(i) = remove { env.panels.remove(i); }
    ui.horizontal_wrapped(|ui| {
        if ui.button("+ Panel facing me").clicked() {
            let f = cam.forward();
            env.panels.push(PanelLight { center: cam.position + f * 3.0, normal: -f, width: 2.0, height: 1.0,
                color: Vec3::new(1.0, 0.95, 0.9), intensity: 4.0, two_sided: false });
        }
        if ui.button("+ Ceiling panel").clicked() {
            env.panels.push(PanelLight { center: cam.position + Vec3::new(0.0, 2.5, 0.0),
                normal: Vec3::new(0.0, -1.0, 0.0), width: 2.0, height: 2.0,
                color: Vec3::new(1.0, 0.95, 0.9), intensity: 4.0, two_sided: false });
        }
    });
}
