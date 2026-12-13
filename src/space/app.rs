//! Space demo: a small ship in orbit around Earth with four outward-facing cameras.
//!
//! Each camera feeds a "screen". A screen can show its camera, act as a plain light
//! panel, or play a lighting effect (an explosion flash), and any screen can be popped
//! out into its own native window, moved onto an external display and made fullscreen.
//! That is the building block for a physical cockpit set with monitors as windows.
use super::gpu::{self, Uniforms, View};
use super::orbit::{BurnDir, DVec3, Elements, System, EARTH_DAY};
use crate::ui::widgets;
use eframe::egui::{self, Color32, RichText};
use eframe::egui_wgpu;
use std::f64::consts::TAU;
use std::time::Instant;

const WARPS: [f64; 8] = [0.0, 1.0, 5.0, 10.0, 50.0, 100.0, 500.0, 1000.0];

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum ScreenMode {
    /// Show what a camera mounted on the hull sees
    Camera,
    /// A plain light panel (for lighting people and props on set)
    Light,
    /// Plays a flash that decays into flickering fire light
    Explosion,
}

#[derive(Clone, Debug)]
pub struct ScreenCfg {
    pub name: String,
    pub mode: ScreenMode,
    /// Camera direction on the ship: yaw 0 = nose, 90 = right; pitch up is positive
    pub yaw: f32,
    pub pitch: f32,
    pub fov: f32,
    pub light: [f32; 3],
    pub brightness: f32,
    pub boom_at: Option<Instant>,
    pub window: bool,
    pub fullscreen: bool,
}

impl ScreenCfg {
    fn camera(name: &str, yaw: f32) -> Self {
        Self { name: name.into(), mode: ScreenMode::Camera, yaw, pitch: -12.0, fov: 70.0, light: [1.0, 0.95, 0.85],
               brightness: 1.0, boom_at: None, window: false, fullscreen: false }
    }
}

pub struct SpaceDemo {
    pub sys: System,
    pub ship: usize,
    warp: usize,
    throttle: f64,
    burn: Option<BurnDir>,
    pub screens: Vec<ScreenCfg>,
    roll: f32,
    last: Instant,
    fps: f32,
    exposure: f32,
    atmosphere: bool,
    clouds: bool,
    city_lights: bool,
    density: f32,
    sun_dir: DVec3,
    path: Vec<DVec3>,
    path_age: f32,
    pub back_to_menu: bool,
}

impl SpaceDemo {
    pub fn new(rs: &egui_wgpu::RenderState) -> Self {
        gpu::init(rs);
        let (sys, ship) = System::earth_moon_ship();
        let mut s = Self {
            sys, ship, warp: 1, throttle: 1.0, burn: None,
            screens: vec![
                ScreenCfg::camera("Front", 0.0), ScreenCfg::camera("Right", 90.0),
                ScreenCfg::camera("Back", 180.0), ScreenCfg::camera("Left", 270.0),
            ],
            roll: 0.0, last: Instant::now(), fps: 60.0, exposure: 1.0, atmosphere: true, clouds: true,
            city_lights: true, density: 0.5, sun_dir: DVec3::new(0.2, 0.15, -1.0).normalize(),
            path: Vec::new(), path_age: 99.0, back_to_menu: false,
        };
        if let Ok(t) = std::env::var("RAY_SPACE_TIME") {
            if let Ok(t) = t.parse::<f64>() { s.sys.step(t); }
        }
        s
    }

    /// Ship axes in world space: forward follows the orbit (prograde), up points away from Earth
    pub fn ship_axes(&self) -> (DVec3, DVec3, DVec3) {
        let f = self.sys.orbit_frame(self.ship);
        let (fwd, up) = match f { Some(f) => (f.prograde, f.radial_out), None => (DVec3::Z * -1.0, DVec3::Y) };
        let right = fwd.cross(up).normalize();
        let r = self.roll.to_radians() as f64;
        let up = up.rotate(fwd, r);
        let right = right.rotate(fwd, r);
        (fwd, right, up)
    }

    pub fn camera_uniforms(&self, cfg: &ScreenCfg, aspect: f32) -> Uniforms {
        let (fwd, right, up) = self.ship_axes();
        let (yaw, pitch) = ((cfg.yaw as f64).to_radians(), (cfg.pitch as f64).to_radians());
        let d = (fwd * (yaw.cos() * pitch.cos()) + right * (yaw.sin() * pitch.cos()) + up * pitch.sin()).normalize();
        let cr = d.cross(up).normalize();
        let cu = cr.cross(d);
        let t = (cfg.fov as f64).to_radians() * 0.5;
        let th = t.tan();
        let cr = cr * (th * aspect as f64);
        let cu = cu * th;
        let ship = self.sys.bodies[self.ship].pos;
        let body = |name: &str| {
            let b = self.sys.find(name).map(|i| &self.sys.bodies[i]);
            b.map(|b| { let c = (b.pos - ship) / 1000.0; [c.x as f32, c.y as f32, c.z as f32, (b.radius / 1000.0) as f32] })
                .unwrap_or([0.0, 0.0, 0.0, 0.0])
        };
        let spin = (self.sys.time / EARTH_DAY * TAU) % TAU;
        let v4 = |v: DVec3, w: f32| [v.x as f32, v.y as f32, v.z as f32, w];
        Uniforms {
            cam_f: v4(d, 0.0), cam_r: v4(cr, 0.0), cam_u: v4(cu, 0.0),
            earth: body("Earth"), moon: body("Moon"),
            sun: v4(self.sun_dir, 22.0),
            spin: [spin.cos() as f32, spin.sin() as f32, (self.sys.time % 1.0e6) as f32, self.exposure],
            params: [self.atmosphere as u8 as f32, self.clouds as u8 as f32, self.city_lights as u8 as f32, self.density],
        }
    }

    fn controls(&mut self, ctx: &egui::Context) {
        if ctx.wants_keyboard_input() { return; }
        ctx.input(|i| {
            use egui::Key;
            let held = [(Key::W, BurnDir::Prograde), (Key::S, BurnDir::Retrograde), (Key::A, BurnDir::AntiNormal),
                        (Key::D, BurnDir::Normal), (Key::Q, BurnDir::RadialIn), (Key::E, BurnDir::RadialOut)];
            if let Some((_, b)) = held.iter().find(|(k, _)| i.key_down(*k)) { self.burn = Some(*b); }
            if i.key_pressed(Key::Period) { self.warp = (self.warp + 1).min(WARPS.len() - 1); }
            if i.key_pressed(Key::Comma) { self.warp = self.warp.saturating_sub(1); }
            if i.key_pressed(Key::P) { self.warp = if self.warp == 0 { 1 } else { 0 }; }
        });
    }

    fn simulate(&mut self, dt: f64) {
        match self.burn {
            Some(b) => self.sys.aim(self.ship, b, self.throttle),
            None => self.sys.cut_engines(),
        }
        self.sys.step(dt * WARPS[self.warp]);
    }

    fn side_panel(&mut self, ctx: &egui::Context) {
        egui::SidePanel::left("space_panel").default_width(310.0).show(ctx, |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("ORBIT").strong().size(20.0).color(crate::ui::accent()));
                    ui.label(RichText::new(format!("{:.0} FPS", self.fps)).weak());
                });
                let el = self.sys.elements(self.ship);
                let alt = self.sys.altitude(self.ship).unwrap_or(0.0);
                let speed = self.sys.relative(self.ship).map(|(_, v, _)| v.length()).unwrap_or(0.0);
                let ship = &self.sys.bodies[self.ship];
                widgets::section(ui, "Ship", |ui| {
                    widgets::stat(ui, "Mission time", clock(self.sys.time));
                    widgets::stat(ui, "Altitude", format!("{:.1} km", alt / 1000.0));
                    widgets::stat(ui, "Speed", format!("{:.0} m/s", speed));
                    if let Some(el) = el { orbit_stats(ui, &el, self.sys.bodies[0].radius); }
                    widgets::stat(ui, "Propellant", format!("{:.0} kg", ship.fuel()));
                    widgets::stat(ui, "Delta-v left", format!("{:.0} m/s", ship.delta_v_left()));
                    if ship.landed_on.is_some() { ui.colored_label(Color32::from_rgb(255, 120, 90), "Down on the surface"); }
                });
                widgets::section(ui, "Time", |ui| {
                    ui.horizontal_wrapped(|ui| {
                        for (k, w) in WARPS.iter().enumerate() {
                            let label = if *w == 0.0 { "pause".to_string() } else { format!("{w}x") };
                            if ui.selectable_label(self.warp == k, label).clicked() { self.warp = k; }
                        }
                    });
                });
                widgets::section(ui, "Engine (hold)", |ui| {
                    ui.add(egui::Slider::new(&mut self.throttle, 0.05..=1.0).text("throttle"));
                    let mut held = None;
                    egui::Grid::new("burns").num_columns(2).show(ui, |ui| {
                        for (row, (a, b)) in [(BurnDir::Prograde, BurnDir::Retrograde), (BurnDir::Normal, BurnDir::AntiNormal),
                                              (BurnDir::RadialOut, BurnDir::RadialIn)].into_iter().enumerate() {
                            for d in [a, b] {
                                let r = ui.add_sized([130.0, 24.0], egui::Button::new(format!("{d:?}")).sense(egui::Sense::drag()));
                                if r.is_pointer_button_down_on() { held = Some(d); }
                            }
                            let _ = row;
                            ui.end_row();
                        }
                    });
                    if held.is_some() { self.burn = held; }
                    ui.label(RichText::new("Keys: W/S pro/retro, A/D normal, Q/E radial, ,/. warp, P pause").small().weak());
                    if ui.button("Reset orbit").clicked() {
                        let (sys, ship) = System::earth_moon_ship();
                        let t = self.sys.time;
                        self.sys = sys; self.ship = ship; self.sys.step(t);
                    }
                });
                widgets::section(ui, "Orbit map", |ui| self.orbit_map(ui));
                widgets::section(ui, "Screens", |ui| self.screen_settings(ui));
                egui::CollapsingHeader::new("Look").default_open(false).show(ui, |ui| {
                    ui.add(egui::Slider::new(&mut self.exposure, 0.2..=4.0).logarithmic(true).text("exposure"));
                    ui.add(egui::Slider::new(&mut self.density, 0.0..=4.0).text("atmosphere density"));
                    ui.checkbox(&mut self.atmosphere, "volumetric atmosphere");
                    ui.checkbox(&mut self.clouds, "clouds");
                    ui.checkbox(&mut self.city_lights, "city lights");
                    ui.add(egui::Slider::new(&mut self.roll, -180.0..=180.0).text("ship roll"));
                });
                ui.add_space(8.0);
                if ui.button("Back to menu").clicked() { self.back_to_menu = true; }
            });
        });
    }

    fn screen_settings(&mut self, ui: &mut egui::Ui) {
        if ui.button("Explode all light screens").clicked() {
            for s in self.screens.iter_mut().filter(|s| s.mode != ScreenMode::Camera) {
                s.mode = ScreenMode::Explosion; s.boom_at = Some(Instant::now());
            }
        }
        for (k, s) in self.screens.iter_mut().enumerate() {
            egui::CollapsingHeader::new(format!("{}  ({})", s.name, mode_name(s.mode))).id_salt(("screen", k)).show(ui, |ui| {
                ui.horizontal(|ui| {
                    for m in [ScreenMode::Camera, ScreenMode::Light, ScreenMode::Explosion] {
                        if ui.selectable_label(s.mode == m, mode_name(m)).clicked() {
                            s.mode = m;
                            if m == ScreenMode::Explosion { s.boom_at = Some(Instant::now()); }
                        }
                    }
                });
                match s.mode {
                    ScreenMode::Camera => {
                        ui.add(egui::Slider::new(&mut s.yaw, 0.0..=360.0).text("yaw"));
                        ui.add(egui::Slider::new(&mut s.pitch, -90.0..=90.0).text("pitch"));
                        ui.add(egui::Slider::new(&mut s.fov, 20.0..=120.0).text("field of view"));
                    }
                    ScreenMode::Light => {
                        ui.horizontal(|ui| { ui.label("colour"); ui.color_edit_button_rgb(&mut s.light); });
                        ui.add(egui::Slider::new(&mut s.brightness, 0.0..=1.0).text("brightness"));
                    }
                    ScreenMode::Explosion => {
                        if ui.button("Trigger").clicked() { s.boom_at = Some(Instant::now()); }
                    }
                }
                ui.checkbox(&mut s.window, "own window (drag it to a display)");
                if s.window { ui.checkbox(&mut s.fullscreen, "fullscreen on that display"); }
            });
        }
    }

    fn orbit_map(&mut self, ui: &mut egui::Ui) {
        let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 220.0), egui::Sense::hover());
        let p = ui.painter_at(rect);
        p.rect_filled(rect, 6.0, Color32::from_rgb(8, 10, 18));
        let Some((r, v, parent)) = self.sys.relative(self.ship) else { return };
        // Look straight down on the orbital plane
        let n = r.cross(v).normalize();
        let e1 = r.normalize();
        let e2 = n.cross(e1);
        let far = self.path.iter().map(|q| q.length()).fold(parent.radius * 1.3, f64::max);
        let scale = (rect.width().min(rect.height()) as f64 * 0.45) / far;
        let to = |q: DVec3| rect.center() + egui::vec2((q.dot(e1) * scale) as f32, -(q.dot(e2) * scale) as f32);
        p.circle_filled(rect.center(), (parent.radius * scale) as f32, Color32::from_rgb(30, 80, 160));
        p.circle_stroke(rect.center(), ((parent.radius + 100_000.0) * scale) as f32, (1.0, Color32::from_rgb(80, 140, 220)));
        let pts: Vec<egui::Pos2> = self.path.iter().map(|q| to(*q)).collect();
        p.add(egui::Shape::line(pts, (1.5, Color32::from_rgb(120, 220, 160))));
        p.circle_filled(to(r), 4.0, Color32::WHITE);
        p.text(rect.left_top() + egui::vec2(6.0, 4.0), egui::Align2::LEFT_TOP, "top-down on the orbit plane",
               egui::FontId::proportional(11.0), Color32::from_gray(140));
    }

    fn refresh_path(&mut self, dt: f32) {
        self.path_age += dt;
        if self.path_age < 0.25 && self.burn.is_none() { return; }
        self.path_age = 0.0;
        let span = self.sys.elements(self.ship).map(|e| e.period).filter(|p| p.is_finite()).unwrap_or(6.0 * 3600.0).min(12.0 * 3600.0);
        let mut sim = self.sys.clone();
        sim.max_step = (span / 4000.0).max(1.0);
        self.path = sim.predict(self.ship, span, 240);
    }

    /// Draw one screen into `rect`
    fn paint_screen(&self, ui: &mut egui::Ui, rect: egui::Rect, k: usize, label: bool) {
        let s = &self.screens[k];
        match s.mode {
            ScreenMode::Camera => {
                let u = self.camera_uniforms(s, rect.width() / rect.height().max(1.0));
                gpu::draw(ui, rect, View { slot: k, uniforms: u });
            }
            ScreenMode::Light => {
                let c = s.light.map(|x| (x * s.brightness * 255.0) as u8);
                ui.painter().rect_filled(rect, 0.0, Color32::from_rgb(c[0], c[1], c[2]));
            }
            ScreenMode::Explosion => {
                let t = s.boom_at.map(|t| t.elapsed().as_secs_f32()).unwrap_or(99.0);
                let c = explosion_light(t);
                ui.painter().rect_filled(rect, 0.0, Color32::from_rgb(c[0], c[1], c[2]));
                ui.ctx().request_repaint();
            }
        }
        if label {
            ui.painter().text(rect.left_top() + egui::vec2(8.0, 6.0), egui::Align2::LEFT_TOP, &s.name,
                              egui::FontId::proportional(13.0), Color32::from_white_alpha(180));
        }
    }

    fn windows(&mut self, ctx: &egui::Context) {
        for k in 0..self.screens.len() {
            if !self.screens[k].window { continue; }
            let s = &self.screens[k];
            let id = egui::ViewportId::from_hash_of(("ray_screen", k));
            let builder = egui::ViewportBuilder::default()
                .with_title(format!("Ray Engine - {}", s.name))
                .with_inner_size([960.0, 540.0])
                .with_fullscreen(s.fullscreen);
            let mut close = false;
            ctx.show_viewport_immediate(id, builder, |ctx, _class| {
                egui::CentralPanel::default().frame(egui::Frame::none().fill(Color32::BLACK)).show(ctx, |ui| {
                    let rect = ui.max_rect();
                    self.paint_screen(ui, rect, k, false);
                });
                if ctx.input(|i| i.viewport().close_requested()) { close = true; }
                if ctx.input(|i| i.key_pressed(egui::Key::Escape)) { close = true; }
            });
            if close { self.screens[k].window = false; self.screens[k].fullscreen = false; }
        }
    }
}

fn mode_name(m: ScreenMode) -> &'static str {
    match m { ScreenMode::Camera => "camera", ScreenMode::Light => "light", ScreenMode::Explosion => "explosion" }
}

/// Colour of explosion light `t` seconds after the blast: a white flash, then orange fire that flickers out
pub fn explosion_light(t: f32) -> [u8; 3] {
    if t < 0.0 || t > 6.0 { return [0, 0, 0]; }
    let flash = (-t * 9.0).exp();
    let fire = (t * 6.0).min(1.0) * (-t * 0.8).exp();
    let flicker = 0.75 + 0.25 * ((t * 31.0).sin() * (t * 17.0).cos());
    let f = fire * flicker;
    let r = (flash + f * 1.0).min(1.0);
    let g = (flash + f * 0.45).min(1.0);
    let b = (flash * 0.9 + f * 0.1).min(1.0);
    [(r * 255.0) as u8, (g * 255.0) as u8, (b * 255.0) as u8]
}

fn clock(t: f64) -> String {
    let s = t as u64;
    format!("{}d {:02}:{:02}:{:02}", s / 86400, s / 3600 % 24, s / 60 % 60, s % 60)
}

fn orbit_stats(ui: &mut egui::Ui, el: &Elements, radius: f64) {
    let km = |m: f64| if m.is_finite() { format!("{:.1} km", (m - radius) / 1000.0) } else { "escape".into() };
    widgets::stat(ui, "Apoapsis", km(el.apoapsis));
    widgets::stat(ui, "Periapsis", km(el.periapsis));
    widgets::stat(ui, "Inclination", format!("{:.1} deg", el.inclination.to_degrees()));
    widgets::stat(ui, "Eccentricity", format!("{:.4}", el.e));
    if el.period.is_finite() { widgets::stat(ui, "Period", format!("{:.1} min", el.period / 60.0)); }
}

impl eframe::App for SpaceDemo {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let now = Instant::now();
        let dt = (now - self.last).as_secs_f32().min(0.1);
        self.last = now;
        self.fps = self.fps * 0.92 + (1.0 / dt.max(1e-4)) * 0.08;
        self.burn = None;
        self.controls(ctx);
        self.side_panel(ctx);
        self.simulate(dt as f64);
        self.refresh_path(dt);

        egui::CentralPanel::default().frame(egui::Frame::none().fill(Color32::BLACK)).show(ctx, |ui| {
            let rect = ui.max_rect();
            let shown: Vec<usize> = (0..self.screens.len()).filter(|k| !self.screens[*k].window).collect();
            if shown.is_empty() {
                ui.centered_and_justified(|ui| ui.label("All screens are in their own windows"));
                return;
            }
            let cols = if shown.len() == 1 { 1 } else { 2 };
            let rows = shown.len().div_ceil(cols);
            let (w, h) = (rect.width() / cols as f32, rect.height() / rows as f32);
            for (n, k) in shown.into_iter().enumerate() {
                let (c, r) = ((n % cols) as f32, (n / cols) as f32);
                let cell = egui::Rect::from_min_size(rect.min + egui::vec2(c * w, r * h), egui::vec2(w, h)).shrink(1.0);
                self.paint_screen(ui, cell, k, true);
            }
            if self.burn.is_some() {
                ui.painter().text(rect.center_bottom() - egui::vec2(0.0, 16.0), egui::Align2::CENTER_BOTTOM,
                                  format!("BURN {:?}", self.burn.unwrap()), egui::FontId::proportional(18.0),
                                  Color32::from_rgb(255, 170, 80));
            }
        });
        self.windows(ctx);
        ctx.request_repaint();
    }
}
