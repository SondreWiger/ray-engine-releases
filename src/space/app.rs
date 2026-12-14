//! Space demo: a small ship in orbit around Earth with four outward-facing cameras.
//!
//! Everything is under your control from the side panel: the orbit (type in any orbit,
//! click on the map to put the ship somewhere, or draw a route for the autopilot), the
//! engine (unlimited propellant by default), the ship's attitude, time, the Sun, Earth's
//! spin and the Moon, and every screen.
//!
//! Each camera feeds a "screen". A screen can show its camera, act as a plain light
//! panel, or play a lighting effect (an explosion flash), and any screen can be popped
//! out into its own native window, moved onto an external display and made fullscreen.
use super::gpu::{self, Uniforms, View};
use super::map::{MapAction, MapView, Tool};
use super::orbit::{BurnDir, DVec3, Elements, Route, System, EARTH_DAY};
use crate::ui::widgets;
use eframe::egui::{self, Color32, RichText};
use eframe::egui_wgpu;
use std::f64::consts::TAU;
use std::time::Instant;

const WARP_PRESETS: [f64; 9] = [1.0, 5.0, 10.0, 50.0, 100.0, 500.0, 1000.0, 10_000.0, 100_000.0];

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

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Tab { Cameras, Map, Split }

/// What the ship's nose points at (the cameras are fixed to the hull)
#[derive(Clone, Copy, PartialEq, Debug)]
enum Attitude {
    /// Nose along the direction of travel, roof away from the planet
    Orbit,
    /// Nose at the Moon
    Moon,
    /// Nose straight down at the planet
    Planet,
    /// Holds whatever orientation it had when you picked this
    Fixed { fwd: DVec3, up: DVec3 },
}

/// Fields of the orbit editor (altitudes in km, angles in degrees)
#[derive(Clone, Copy)]
struct OrbitForm { peri: f64, apo: f64, inc: f64, lan: f64, argp: f64, nu: f64 }

impl OrbitForm {
    fn from(el: &Elements, radius: f64) -> Self {
        let fin = |m: f64| if m.is_finite() { (m - radius) / 1000.0 } else { 100_000.0 };
        Self { peri: fin(el.periapsis), apo: fin(el.apoapsis), inc: el.inclination.to_degrees(),
               lan: el.lan.to_degrees(), argp: el.arg_periapsis.to_degrees(), nu: el.true_anomaly.to_degrees() }
    }
}

pub struct SpaceDemo {
    pub sys: System,
    pub ship: usize,
    warp: f64,
    paused: bool,
    throttle: f64,
    burn: Option<BurnDir>,
    pub screens: Vec<ScreenCfg>,
    attitude: Attitude,
    yaw_off: f32,
    pitch_off: f32,
    roll: f32,
    last: Instant,
    fps: f32,
    exposure: f32,
    atmosphere: bool,
    clouds: bool,
    city_lights: bool,
    density: f32,
    sun_az: f32,
    sun_el: f32,
    spin_rate: f64,
    spin_angle: f64,
    moon_gravity: bool,
    moon_mu: f64,
    kick: f64,
    path: Vec<DVec3>,
    path_age: f32,
    tab: Tab,
    map: MapView,
    form: Option<OrbitForm>,
    route_speed: f64,
    route_accel: f64,
    route_loop: bool,
    pub back_to_menu: bool,
}

impl SpaceDemo {
    pub fn new(rs: &egui_wgpu::RenderState) -> Self {
        gpu::init(rs);
        let (sys, ship) = System::earth_moon_ship();
        let moon_mu = sys.find("Moon").map(|m| sys.bodies[m].mu).unwrap_or(0.0);
        let mut s = Self {
            sys, ship, warp: 1.0, paused: false, throttle: 1.0, burn: None,
            screens: vec![
                ScreenCfg::camera("Front", 0.0), ScreenCfg::camera("Right", 90.0),
                ScreenCfg::camera("Back", 180.0), ScreenCfg::camera("Left", 270.0),
            ],
            attitude: Attitude::Orbit, yaw_off: 0.0, pitch_off: 0.0, roll: 0.0,
            last: Instant::now(), fps: 60.0, exposure: 1.0, atmosphere: true, clouds: true,
            city_lights: true, density: 0.5, sun_az: 11.3, sun_el: 8.3, spin_rate: 1.0, spin_angle: 0.0,
            moon_gravity: true, moon_mu, kick: 100.0,
            path: Vec::new(), path_age: 99.0, tab: Tab::Cameras, map: MapView::default(), form: None,
            route_speed: 0.0, route_accel: 30.0, route_loop: true, back_to_menu: false,
        };
        s.map.align_to_orbit(&s.sys, s.ship);
        if let Ok(t) = std::env::var("RAY_SPACE_TIME") {
            if let Ok(t) = t.parse::<f64>() { s.advance(t); }
        }
        if let Ok(t) = std::env::var("RAY_SPACE_TAB") {
            s.tab = match t.as_str() { "map" => Tab::Map, "split" => Tab::Split, _ => Tab::Cameras };
        }
        s
    }

    fn sun_dir(&self) -> DVec3 {
        let (az, el) = ((self.sun_az as f64).to_radians(), (self.sun_el as f64).to_radians());
        DVec3::new(az.sin() * el.cos(), el.sin(), -az.cos() * el.cos())
    }

    fn advance(&mut self, dt: f64) {
        self.sys.step(dt);
        self.spin_angle = (self.spin_angle + dt / EARTH_DAY * TAU * self.spin_rate).rem_euclid(TAU);
    }

    /// Ship axes in world space (forward, right, up)
    pub fn ship_axes(&self) -> (DVec3, DVec3, DVec3) {
        let ship = &self.sys.bodies[self.ship];
        let to = |name: &str| self.sys.find(name).map(|j| (self.sys.bodies[j].pos - ship.pos).normalize());
        let frame = self.sys.orbit_frame(self.ship);
        let (orbit_fwd, orbit_up) = match frame { Some(f) => (f.prograde, f.radial_out), None => (DVec3::Z * -1.0, DVec3::Y) };
        let (fwd, up_hint) = match self.attitude {
            Attitude::Orbit => (orbit_fwd, orbit_up),
            Attitude::Moon => (to("Moon").unwrap_or(orbit_fwd), orbit_up),
            Attitude::Planet => (-orbit_up, orbit_fwd),
            Attitude::Fixed { fwd, up } => (fwd, up),
        };
        let mut right = fwd.cross(up_hint).normalize();
        if right.length() < 0.5 { right = fwd.cross(DVec3::Y).normalize(); }
        let up = right.cross(fwd).normalize();
        // Manual offsets: yaw around up, pitch around right, roll around forward
        let (y, p, r) = ((self.yaw_off as f64).to_radians(), (self.pitch_off as f64).to_radians(), (self.roll as f64).to_radians());
        let fwd2 = fwd.rotate(up, -y);
        let right2 = right.rotate(up, -y);
        let fwd3 = fwd2.rotate(right2, p);
        let up3 = up.rotate(right2, p);
        let up4 = up3.rotate(fwd3, r);
        let right4 = fwd3.cross(up4).normalize();
        (fwd3, right4, up4)
    }

    pub fn camera_uniforms(&self, cfg: &ScreenCfg, aspect: f32) -> Uniforms {
        let (fwd, right, up) = self.ship_axes();
        let (yaw, pitch) = ((cfg.yaw as f64).to_radians(), (cfg.pitch as f64).to_radians());
        let d = (fwd * (yaw.cos() * pitch.cos()) + right * (yaw.sin() * pitch.cos()) + up * pitch.sin()).normalize();
        let mut cr = d.cross(up).normalize();
        if cr.length() < 0.5 { cr = right; }
        let cu = cr.cross(d);
        let th = ((cfg.fov as f64).to_radians() * 0.5).tan();
        let cr = cr * (th * aspect as f64);
        let cu = cu * th;
        let ship = self.sys.bodies[self.ship].pos;
        let body = |name: &str| {
            let b = self.sys.find(name).map(|i| &self.sys.bodies[i]);
            b.map(|b| { let c = (b.pos - ship) / 1000.0; [c.x as f32, c.y as f32, c.z as f32, (b.radius / 1000.0) as f32] })
                .unwrap_or([0.0, 0.0, 0.0, 0.0])
        };
        let v4 = |v: DVec3, w: f32| [v.x as f32, v.y as f32, v.z as f32, w];
        Uniforms {
            cam_f: v4(d, 0.0), cam_r: v4(cr, 0.0), cam_u: v4(cu, 0.0),
            earth: body("Earth"), moon: body("Moon"),
            sun: v4(self.sun_dir(), 22.0),
            spin: [self.spin_angle.cos() as f32, self.spin_angle.sin() as f32, (self.sys.time % 1.0e6) as f32, self.exposure],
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
            if i.key_pressed(Key::Period) { self.warp = (self.warp * 2.0).min(100_000.0); }
            if i.key_pressed(Key::Comma) { self.warp = (self.warp / 2.0).max(0.1); }
            if i.key_pressed(Key::P) { self.paused = !self.paused; }
            if i.key_pressed(Key::M) { self.tab = if self.tab == Tab::Map { Tab::Cameras } else { Tab::Map }; }
        });
    }

    fn simulate(&mut self, dt: f64) {
        if let Some(b) = self.burn {
            // Taking the stick cancels the autopilot
            if let Some(r) = self.sys.bodies[self.ship].route.as_mut() { r.active = false; }
            self.sys.aim(self.ship, b, self.throttle);
        } else {
            self.sys.cut_engines();
        }
        if !self.paused { self.advance(dt * self.warp); }
    }

    fn engine(&mut self) -> Option<&mut super::orbit::Engine> { self.sys.bodies[self.ship].engine.as_mut() }

    fn side_panel(&mut self, ctx: &egui::Context) {
        egui::SidePanel::left("space_panel").default_width(320.0).show(ctx, |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("ORBIT").strong().size(20.0).color(crate::ui::accent()));
                    ui.label(RichText::new(format!("{:.0} FPS", self.fps)).weak());
                });
                ui.horizontal(|ui| {
                    for (t, name) in [(Tab::Cameras, "Cameras"), (Tab::Map, "Map (M)"), (Tab::Split, "Both")] {
                        if ui.selectable_label(self.tab == t, name).clicked() { self.tab = t; }
                    }
                });
                self.ship_section(ui);
                self.time_section(ui);
                self.engine_section(ui);
                self.route_section(ui);
                self.orbit_editor(ui);
                self.attitude_section(ui);
                self.world_section(ui);
                egui::CollapsingHeader::new("Screens").default_open(false).show(ui, |ui| self.screen_settings(ui));
                egui::CollapsingHeader::new("Look").default_open(false).show(ui, |ui| {
                    ui.add(egui::Slider::new(&mut self.exposure, 0.2..=4.0).logarithmic(true).text("exposure"));
                    ui.add(egui::Slider::new(&mut self.density, 0.0..=4.0).text("atmosphere density"));
                    ui.checkbox(&mut self.atmosphere, "volumetric atmosphere");
                    ui.checkbox(&mut self.clouds, "clouds");
                    ui.checkbox(&mut self.city_lights, "city lights");
                });
                ui.add_space(8.0);
                if ui.button("Back to menu").clicked() { self.back_to_menu = true; }
            });
        });
    }

    fn ship_section(&mut self, ui: &mut egui::Ui) {
        let el = self.sys.elements(self.ship);
        let alt = self.sys.altitude(self.ship).unwrap_or(0.0);
        let speed = self.sys.relative(self.ship).map(|(_, v, _)| v.length()).unwrap_or(0.0);
        let radius = self.sys.relative(self.ship).map(|(_, _, p)| p.radius).unwrap_or(0.0);
        let ship = &self.sys.bodies[self.ship];
        widgets::section(ui, "Ship", |ui| {
            widgets::stat(ui, "Mission time", clock(self.sys.time));
            widgets::stat(ui, "Altitude", format!("{:.1} km", alt / 1000.0));
            widgets::stat(ui, "Speed", format!("{:.0} m/s", speed));
            if let Some(el) = el { orbit_stats(ui, &el, radius); }
            let dv = ship.delta_v_left();
            if dv.is_finite() {
                widgets::stat(ui, "Propellant", format!("{:.0} kg", ship.fuel()));
                widgets::stat(ui, "Delta-v left", format!("{:.0} m/s", dv));
            } else {
                widgets::stat(ui, "Propellant", "unlimited");
            }
            if let Some(r) = ship.route.as_ref().filter(|r| r.active) {
                widgets::stat(ui, "Autopilot", format!("point {} of {}", r.next + 1, r.points.len()));
            }
            if ship.landed_on.is_some() { ui.colored_label(Color32::from_rgb(255, 120, 90), "Down on the surface"); }
        });
    }

    fn time_section(&mut self, ui: &mut egui::Ui) {
        widgets::section(ui, "Time", |ui| {
            ui.horizontal(|ui| {
                if ui.button(if self.paused { "Play" } else { "Pause" }).clicked() { self.paused = !self.paused; }
                ui.add(egui::Slider::new(&mut self.warp, 0.1..=100_000.0).logarithmic(true).suffix("x").text("warp"));
            });
            ui.horizontal_wrapped(|ui| {
                for w in WARP_PRESETS {
                    let label = if w >= 1000.0 { format!("{}k", w / 1000.0) } else { format!("{w}") };
                    if ui.selectable_label(self.warp == w, label).clicked() { self.warp = w; self.paused = false; }
                }
            });
            ui.horizontal(|ui| {
                ui.label("Skip ahead");
                for (label, secs) in [("1 min", 60.0), ("10 min", 600.0), ("1 h", 3600.0)] {
                    if ui.button(label).clicked() { self.advance(secs); }
                }
                if ui.button("1 orbit").clicked() {
                    if let Some(p) = self.sys.elements(self.ship).map(|e| e.period).filter(|p| p.is_finite()) { self.advance(p); }
                }
            });
        });
    }

    fn engine_section(&mut self, ui: &mut egui::Ui) {
        widgets::section(ui, "Engine", |ui| {
            if let Some(e) = self.engine() {
                let mut kn = e.max_thrust / 1000.0;
                if ui.add(egui::Slider::new(&mut kn, 1.0..=5000.0).logarithmic(true).suffix(" kN").text("max thrust")).changed() {
                    e.max_thrust = kn * 1000.0;
                }
                ui.checkbox(&mut e.unlimited, "unlimited propellant");
            }
            if self.engine().map(|e| !e.unlimited).unwrap_or(false) && ui.button("Refuel").clicked() {
                let b = &mut self.sys.bodies[self.ship];
                b.mass = b.dry_mass * 1.5;
            }
            ui.add(egui::Slider::new(&mut self.throttle, 0.01..=1.0).text("throttle"));
            let mut held = None;
            egui::Grid::new("burns").num_columns(2).show(ui, |ui| {
                for (a, b) in [(BurnDir::Prograde, BurnDir::Retrograde), (BurnDir::Normal, BurnDir::AntiNormal),
                               (BurnDir::RadialOut, BurnDir::RadialIn)] {
                    for d in [a, b] {
                        let r = ui.add_sized([135.0, 22.0], egui::Button::new(format!("{d:?}")).sense(egui::Sense::drag()));
                        if r.is_pointer_button_down_on() { held = Some(d); }
                    }
                    ui.end_row();
                }
            });
            if held.is_some() { self.burn = held; }
            ui.label(RichText::new("Hold to burn. Keys: W/S, A/D, Q/E. ,/. warp, P pause, M map").small().weak());
            ui.separator();
            ui.horizontal(|ui| {
                ui.label("Instant change");
                ui.add(egui::DragValue::new(&mut self.kick).speed(5.0).range(0.1..=50_000.0).suffix(" m/s"));
            });
            egui::Grid::new("kicks").num_columns(2).show(ui, |ui| {
                for (a, b) in [(BurnDir::Prograde, BurnDir::Retrograde), (BurnDir::Normal, BurnDir::AntiNormal),
                               (BurnDir::RadialOut, BurnDir::RadialIn)] {
                    for d in [a, b] {
                        if ui.add_sized([135.0, 20.0], egui::Button::new(format!("+ {d:?}"))).clicked() {
                            self.sys.kick(self.ship, d, self.kick);
                        }
                    }
                    ui.end_row();
                }
            });
            if ui.button("Circularise here").clicked() {
                if let Some((r, v, p)) = self.sys.relative(self.ship) {
                    let n = r.cross(v).normalize();
                    let want = n.cross(r).normalize() * (p.mu / r.length()).sqrt();
                    let pv = p.vel;
                    self.sys.bodies[self.ship].vel = pv + want;
                }
            }
        });
    }

    fn route_section(&mut self, ui: &mut egui::Ui) {
        widgets::section(ui, "Map tools and autopilot", |ui| {
            ui.horizontal(|ui| {
                for (t, name) in [(Tool::Draw, "Draw route"), (Tool::Place, "Place ship"), (Tool::Pan, "Pan")] {
                    if ui.selectable_label(self.map.tool == t, name).clicked() {
                        self.map.tool = t;
                        if self.tab == Tab::Cameras { self.tab = Tab::Split; }
                    }
                }
            });
            ui.horizontal(|ui| {
                if ui.button("View orbit plane").clicked() { self.map.align_to_orbit(&self.sys, self.ship); }
                if ui.button("View from north").clicked() { self.map.align_to_equator(); }
            });
            ui.horizontal(|ui| {
                ui.checkbox(&mut self.map.follow, "follow ship");
                if ui.button("Zoom Earth").clicked() { self.map.center = DVec3::ZERO; self.map.scale = 40_000.0; self.map.follow = false; }
                if ui.button("Zoom Moon").clicked() { self.map.center = DVec3::ZERO; self.map.scale = 900_000.0; self.map.follow = false; }
            });
            ui.add(egui::Slider::new(&mut self.route_speed, 0.0..=20_000.0).text("route speed m/s (0 = orbital)"));
            ui.add(egui::Slider::new(&mut self.route_accel, 1.0..=500.0).logarithmic(true).text("autopilot max accel m/s²"));
            ui.checkbox(&mut self.route_loop, "loop the route");
            let has = self.sys.bodies[self.ship].route.is_some();
            ui.horizontal(|ui| {
                let active = self.sys.bodies[self.ship].route.as_ref().map(|r| r.active).unwrap_or(false);
                if ui.add_enabled(has, egui::Button::new(if active { "Stop autopilot" } else { "Fly route" })).clicked() {
                    if let Some(r) = self.sys.bodies[self.ship].route.as_mut() { r.active = !active; }
                }
                if ui.add_enabled(has, egui::Button::new("Clear route")).clicked() { self.sys.bodies[self.ship].route = None; }
            });
            if let Some(r) = self.sys.bodies[self.ship].route.as_mut() {
                r.speed = self.route_speed;
                r.max_accel = self.route_accel;
                r.looped = self.route_loop;
            }
            ui.label(RichText::new("Draw: drag on the map. Place: click on the map. Scroll zooms, right-drag pans.").small().weak());
        });
    }

    fn orbit_editor(&mut self, ui: &mut egui::Ui) {
        egui::CollapsingHeader::new("Orbit editor").default_open(false).show(ui, |ui| {
            let Some((_, _, parent)) = self.sys.relative(self.ship) else { return };
            let (radius, parent_i) = (parent.radius, self.sys.bodies[self.ship].parent.unwrap_or(0));
            if self.form.is_none() || ui.button("Read current orbit").clicked() {
                self.form = self.sys.elements(self.ship).map(|e| OrbitForm::from(&e, radius));
            }
            let Some(f) = self.form.as_mut() else { return };
            egui::Grid::new("orbit_form").num_columns(2).show(ui, |ui| {
                let row = |ui: &mut egui::Ui, label: &str, v: &mut f64, speed: f64, suffix: &str| {
                    ui.label(label);
                    ui.add(egui::DragValue::new(v).speed(speed).suffix(suffix));
                    ui.end_row();
                };
                row(ui, "Periapsis altitude", &mut f.peri, 10.0, " km");
                row(ui, "Apoapsis altitude", &mut f.apo, 10.0, " km");
                row(ui, "Inclination", &mut f.inc, 0.5, "°");
                row(ui, "Node longitude", &mut f.lan, 0.5, "°");
                row(ui, "Periapsis angle", &mut f.argp, 0.5, "°");
                row(ui, "Position on orbit", &mut f.nu, 1.0, "°");
            });
            let mut apply = false;
            ui.horizontal(|ui| {
                if ui.button("Apply").clicked() { apply = true; }
                if ui.button("ISS").clicked() { *f = OrbitForm { peri: 415.0, apo: 422.0, inc: 51.6, lan: f.lan, argp: 0.0, nu: f.nu }; }
                if ui.button("GEO").clicked() { *f = OrbitForm { peri: 35_786.0, apo: 35_786.0, inc: 0.0, lan: 0.0, argp: 0.0, nu: f.nu }; }
                if ui.button("Molniya").clicked() { *f = OrbitForm { peri: 600.0, apo: 39_700.0, inc: 63.4, lan: f.lan, argp: 270.0, nu: 0.0 }; }
            });
            if apply {
                let f = *f;
                self.sys.set_orbit(self.ship, parent_i, f.peri.max(0.0) * 1000.0, f.apo.max(0.0) * 1000.0,
                                   f.inc.to_radians(), f.lan.to_radians(), f.argp.to_radians(), f.nu.to_radians());
                self.map.align_to_orbit(&self.sys, self.ship);
            }
        });
    }

    fn attitude_section(&mut self, ui: &mut egui::Ui) {
        egui::CollapsingHeader::new("Ship attitude").default_open(false).show(ui, |ui| {
            let (fwd, _, up) = self.ship_axes();
            ui.horizontal_wrapped(|ui| {
                let modes = [("Along orbit", Attitude::Orbit), ("At Moon", Attitude::Moon), ("At planet", Attitude::Planet),
                             ("Hold current", Attitude::Fixed { fwd, up })];
                for (name, m) in modes {
                    let on = std::mem::discriminant(&self.attitude) == std::mem::discriminant(&m);
                    if ui.selectable_label(on, name).clicked() {
                        self.attitude = m;
                        if matches!(m, Attitude::Fixed { .. }) { self.yaw_off = 0.0; self.pitch_off = 0.0; self.roll = 0.0; }
                    }
                }
            });
            ui.add(egui::Slider::new(&mut self.yaw_off, -180.0..=180.0).text("yaw"));
            ui.add(egui::Slider::new(&mut self.pitch_off, -90.0..=90.0).text("pitch"));
            ui.add(egui::Slider::new(&mut self.roll, -180.0..=180.0).text("roll"));
            if ui.button("Reset offsets").clicked() { self.yaw_off = 0.0; self.pitch_off = 0.0; self.roll = 0.0; }
        });
    }

    fn world_section(&mut self, ui: &mut egui::Ui) {
        egui::CollapsingHeader::new("Sun, Earth and Moon").default_open(false).show(ui, |ui| {
            ui.add(egui::Slider::new(&mut self.sun_az, 0.0..=360.0).text("Sun direction"));
            ui.add(egui::Slider::new(&mut self.sun_el, -90.0..=90.0).text("Sun height"));
            ui.add(egui::Slider::new(&mut self.spin_rate, 0.0..=1000.0).logarithmic(true).text("Earth spin (x real)"));
            let mut deg = self.spin_angle.to_degrees();
            if ui.add(egui::Slider::new(&mut deg, 0.0..=360.0).text("Earth rotation")).changed() { self.spin_angle = deg.to_radians(); }
            if ui.checkbox(&mut self.moon_gravity, "Moon gravity").changed() {
                if let Some(m) = self.sys.find("Moon") { self.sys.bodies[m].mu = if self.moon_gravity { self.moon_mu } else { 0.0 }; }
            }
            if let Some(m) = self.sys.find("Moon") {
                let mut km = self.sys.relative(m).map(|(r, _, _)| r.length() / 1000.0).unwrap_or(384_400.0);
                if ui.add(egui::Slider::new(&mut km, 10_000.0..=1_000_000.0).logarithmic(true).text("Moon distance km")).changed() {
                    if let Some(el) = self.sys.elements(m) {
                        let earth = self.sys.bodies[m].parent.unwrap_or(0);
                        let alt = km * 1000.0 - self.sys.bodies[earth].radius;
                        self.sys.set_orbit(m, earth, alt, alt, el.inclination, el.lan, 0.0, el.true_anomaly + el.arg_periapsis);
                    }
                }
            }
        });
    }

    fn screen_settings(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            if ui.button("Add screen").clicked() && self.screens.len() < gpu::SLOTS {
                let n = self.screens.len();
                self.screens.push(ScreenCfg::camera(&format!("Screen {}", n + 1), 0.0));
            }
            if ui.button("Explode all light screens").clicked() {
                for s in self.screens.iter_mut().filter(|s| s.mode != ScreenMode::Camera) {
                    s.mode = ScreenMode::Explosion; s.boom_at = Some(Instant::now());
                }
            }
        });
        let mut remove = None;
        for (k, s) in self.screens.iter_mut().enumerate() {
            egui::CollapsingHeader::new(format!("{}  ({})", s.name, mode_name(s.mode))).id_salt(("screen", k)).show(ui, |ui| {
                ui.horizontal(|ui| { ui.label("name"); ui.text_edit_singleline(&mut s.name); });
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
                        ui.add(egui::Slider::new(&mut s.fov, 5.0..=150.0).text("field of view"));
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
                if ui.button("Remove screen").clicked() { remove = Some(k); }
            });
        }
        if let Some(k) = remove { self.screens.remove(k); }
    }

    fn refresh_path(&mut self, dt: f32) {
        self.path_age += dt;
        if self.path_age < 0.25 && self.burn.is_none() { return; }
        self.path_age = 0.0;
        let span = self.sys.elements(self.ship).map(|e| e.period).filter(|p| p.is_finite())
            .unwrap_or(6.0 * 3600.0).min(30.0 * 86_400.0);
        let mut sim = self.sys.clone();
        sim.max_step = (span / 4000.0).max(1.0);
        self.path = sim.predict(self.ship, span, 400);
    }

    fn map_action(&mut self, a: MapAction) {
        match a {
            MapAction::None => {}
            MapAction::NewRoute(pts) => {
                let mut r = Route::new(pts);
                r.speed = self.route_speed;
                r.max_accel = self.route_accel;
                r.looped = self.route_loop;
                // start at the drawn point nearest the ship
                if let Some((pos, _, _)) = self.sys.relative(self.ship) {
                    let near = r.points.iter().enumerate()
                        .min_by(|a, b| (*a.1 - pos).length().total_cmp(&(*b.1 - pos).length())).map(|(k, _)| k).unwrap_or(0);
                    r.next = near.max(1).min(r.points.len() - 1);
                }
                self.map.status = format!("Route with {} points: the ship is flying it now", r.points.len());
                self.sys.bodies[self.ship].route = Some(r);
            }
            MapAction::Place(w) => {
                let Some(pi) = self.sys.bodies[self.ship].parent else { return };
                let (pp, pv, mu, radius) = { let p = &self.sys.bodies[pi]; (p.pos, p.vel, p.mu, p.radius) };
                let vel = self.map.normal().cross(w).normalize() * (mu / w.length()).sqrt();
                let b = &mut self.sys.bodies[self.ship];
                b.pos = pp + w;
                b.vel = pv + vel;
                b.landed_on = None;
                if let Some(r) = b.route.as_mut() { r.active = false; }
                self.map.status = format!("Ship placed on a circular orbit at {:.0} km", (w.length() - radius) / 1000.0);
            }
        }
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

    fn camera_grid(&self, ui: &mut egui::Ui, rect: egui::Rect) {
        let shown: Vec<usize> = (0..self.screens.len()).filter(|k| !self.screens[*k].window).collect();
        if shown.is_empty() {
            ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, "All screens are in their own windows",
                              egui::FontId::proportional(14.0), Color32::from_gray(160));
            return;
        }
        let cols = (shown.len() as f32).sqrt().ceil() as usize;
        let rows = shown.len().div_ceil(cols);
        let (w, h) = (rect.width() / cols as f32, rect.height() / rows as f32);
        for (n, k) in shown.into_iter().enumerate() {
            let (c, r) = ((n % cols) as f32, (n / cols) as f32);
            let cell = egui::Rect::from_min_size(rect.min + egui::vec2(c * w, r * h), egui::vec2(w, h)).shrink(1.0);
            self.paint_screen(ui, cell, k, true);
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

    fn map_in(&mut self, ui: &mut egui::Ui, rect: egui::Rect) {
        let path = std::mem::take(&mut self.path);
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect));
        let a = self.map.show(&mut child, &self.sys, self.ship, &path);
        self.path = path;
        self.map_action(a);
    }
}

fn mode_name(m: ScreenMode) -> &'static str {
    match m { ScreenMode::Camera => "camera", ScreenMode::Light => "light", ScreenMode::Explosion => "explosion" }
}

/// Colour of explosion light `t` seconds after the blast: a white flash, then orange fire that flickers out
pub fn explosion_light(t: f32) -> [u8; 3] {
    if !(0.0..=6.0).contains(&t) { return [0, 0, 0]; }
    let flash = (-t * 9.0).exp();
    let fire = (t * 6.0).min(1.0) * (-t * 0.8).exp();
    let flicker = 0.75 + 0.25 * ((t * 31.0).sin() * (t * 17.0).cos());
    let f = fire * flicker;
    let r = (flash + f).min(1.0);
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
    widgets::stat(ui, "Inclination", format!("{:.1}°", el.inclination.to_degrees()));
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
            match self.tab {
                Tab::Cameras => self.camera_grid(ui, rect),
                Tab::Map => self.map_in(ui, rect),
                Tab::Split => {
                    let left = egui::Rect::from_min_max(rect.min, egui::pos2(rect.center().x, rect.max.y));
                    let right = egui::Rect::from_min_max(egui::pos2(rect.center().x, rect.min.y), rect.max);
                    self.map_in(ui, left);
                    self.camera_grid(ui, right);
                }
            }
            if let Some(b) = self.burn {
                ui.painter().text(rect.center_bottom() - egui::vec2(0.0, 16.0), egui::Align2::CENTER_BOTTOM,
                                  format!("BURN {b:?}"), egui::FontId::proportional(18.0), Color32::from_rgb(255, 170, 80));
            }
        });
        self.windows(ctx);
        ctx.request_repaint();
    }
}
