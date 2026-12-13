//! Open-world screen: walk (default) or fly (J) around an endless streamed terrain.
use super::gpu::{self, Frame, View};
use super::streaming::Streamer;
use super::terrain::{self, WATER};
use crate::math::Vec3;
use crate::ui::widgets;
use eframe::egui;
use eframe::egui_wgpu;
use eframe::wgpu;
use std::sync::Arc;
use std::time::Instant;

pub struct OpenWorld {
    device: Arc<wgpu::Device>,
    streamer: Streamer,
    view: View,
    flying: bool,
    vel_y: f32,
    grounded: bool,
    fly_speed: f32,
    walk_speed: f32,
    last: Instant,
    fps: f32,
    render_scale: f32,
    auto_res: bool,
    target_fps: f32,
    fog_mul: f32,
    day_cycle: bool,
    vegetation: bool,
    seed: u32,
    pub back_to_menu: bool,
}

const EYE: f32 = 1.7;

impl OpenWorld {
    pub fn new(rs: &egui_wgpu::RenderState) -> Self {
        gpu::init(rs);
        let seed = 1337;
        let mut w = Self {
            device: rs.device.clone(),
            streamer: Streamer::new(seed),
            view: View { pos: Vec3::default(), yaw: 0.6, pitch: -0.05, fov: 70f32.to_radians(), time: 0.0,
                         sun_elevation: 35.0, sun_azimuth: 140.0, fog: 0.0, ambient: 0.55, toon: false },
            flying: false, vel_y: 0.0, grounded: true, fly_speed: 40.0, walk_speed: 5.0,
            last: Instant::now(), fps: 60.0, render_scale: 1.5, auto_res: true, target_fps: 45.0,
            fog_mul: 1.0, day_cycle: false, vegetation: true, seed, back_to_menu: false,
        };
        w.spawn();
        w
    }

    /// Start standing on dry land near the origin
    fn spawn(&mut self) {
        for k in 0..400 {
            let (a, r) = (k as f32 * 2.399, k as f32 * 40.0);
            let (x, z) = (a.cos() * r, a.sin() * r);
            let h = terrain::height(x, z, self.seed);
            if h > 12.0 && h < 80.0 {
                self.view.pos = Vec3::new(x, h + EYE, z);
                self.vel_y = 0.0;
                return;
            }
        }
        self.view.pos = Vec3::new(0.0, 60.0, 0.0);
    }

    fn ground(&self, x: f32, z: f32) -> f32 { terrain::height(x, z, self.seed).max(WATER - 1.0) }

    fn movement(&mut self, ctx: &egui::Context, dt: f32) {
        if ctx.wants_keyboard_input() { return; }
        let (w, a, s, d, space, shift, left, right, up, down, j, scroll) = ctx.input(|i| (
            i.key_down(egui::Key::W), i.key_down(egui::Key::A), i.key_down(egui::Key::S), i.key_down(egui::Key::D),
            i.key_down(egui::Key::Space), i.modifiers.shift,
            i.key_down(egui::Key::ArrowLeft), i.key_down(egui::Key::ArrowRight),
            i.key_down(egui::Key::ArrowUp), i.key_down(egui::Key::ArrowDown),
            i.key_pressed(egui::Key::J), i.smooth_scroll_delta.y,
        ));
        if j {
            self.flying = !self.flying;
            self.vel_y = 0.0;
        }
        let turn = 1.8 * dt;
        if left { self.view.yaw -= turn; }
        if right { self.view.yaw += turn; }
        if up { self.view.pitch += turn; }
        if down { self.view.pitch -= turn; }
        self.view.pitch = self.view.pitch.clamp(-1.5, 1.5);

        let ax = |p: bool, n: bool| (p as i32 - n as i32) as f32;
        if self.flying {
            if scroll != 0.0 { self.fly_speed = (self.fly_speed * (1.0 + scroll * 0.002)).clamp(2.0, 5000.0); }
            let mut mv = self.view.forward() * ax(w, s) + self.view.flat_right() * ax(d, a)
                + Vec3::new(0.0, ax(space, shift), 0.0);
            if mv.length() > 0.0 { mv = mv.normalize(); }
            self.view.pos = self.view.pos + mv * (self.fly_speed * dt);
            let g = self.ground(self.view.pos.x, self.view.pos.z) + 1.0;
            if self.view.pos.y < g { self.view.pos.y = g; }
        } else {
            let mut mv = self.view.flat_forward() * ax(w, s) + self.view.flat_right() * ax(d, a);
            if mv.length() > 0.0 { mv = mv.normalize(); }
            let sp = if shift { self.walk_speed * 2.4 } else { self.walk_speed };
            let next = self.view.pos + mv * (sp * dt);
            // Don't walk up walls: refuse steps that climb too steeply
            let (h_now, h_next) = (self.ground(self.view.pos.x, self.view.pos.z), self.ground(next.x, next.z));
            let run = (mv * (sp * dt)).length().max(1e-4);
            if (h_next - h_now) / run < 1.4 || !self.grounded {
                self.view.pos.x = next.x;
                self.view.pos.z = next.z;
            }
            if space && self.grounded { self.vel_y = 6.0; self.grounded = false; }
            self.vel_y -= 22.0 * dt;
            self.view.pos.y += self.vel_y * dt;
            let g = self.ground(self.view.pos.x, self.view.pos.z) + EYE;
            if self.view.pos.y <= g {
                self.view.pos.y = g;
                self.vel_y = 0.0;
                self.grounded = true;
            } else if self.view.pos.y - g > 0.3 && self.vel_y <= 0.0 && self.grounded {
                // walking downhill: stick to the ground instead of floating off small bumps
                self.view.pos.y = g;
            }
        }
    }

    fn panel(&mut self, ctx: &egui::Context) {
        egui::Window::new("World").anchor(egui::Align2::LEFT_TOP, [10.0, 10.0]).default_width(310.0)
            .collapsible(true).resizable(false).show(ctx, |ui| {
                let st = self.streamer.stats;
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new(format!("{:.0} FPS", self.fps)).strong().size(20.0));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let mode = if self.flying { "FLYING  (J to walk)" } else { "WALKING  (J to fly)" };
                        ui.label(egui::RichText::new(mode).small().strong().color(crate::ui::accent()));
                    });
                });
                widgets::section(ui, "Stats", |ui| {
                    widgets::stat(ui, "Position", format!("{:.0}, {:.0}, {:.0}", self.view.pos.x, self.view.pos.y, self.view.pos.z));
                    widgets::stat(ui, "View distance", format!("{:.1} km", self.streamer.s.view_km));
                    widgets::stat(ui, "Tiles drawn / wanted", format!("{} / {}", st.drawn, st.wanted));
                    widgets::stat(ui, "Tiles cached / building", format!("{} / {}", st.loaded, st.pending));
                    widgets::stat(ui, "Triangles", format!("{:.2} M", st.tris as f32 / 1e6));
                    widgets::stat(ui, "Trees drawn", format!("{}", st.trees));
                    widgets::stat(ui, "GPU memory", format!("{:.0} MB", st.mem_mb));
                });
                egui::CollapsingHeader::new("Distance & detail").default_open(true).show(ui, |ui| {
                    ui.add(egui::Slider::new(&mut self.streamer.s.view_km, 1.0..=30.0).logarithmic(true).text("view distance (km)"));
                    ui.add(egui::Slider::new(&mut self.streamer.s.detail, 1.2..=4.0).text("detail"));
                    egui::ComboBox::from_label("terrain resolution").selected_text(format!("{}", self.streamer.s.res))
                        .show_ui(ui, |ui| {
                            for r in [16usize, 32, 48, 64] { ui.selectable_value(&mut self.streamer.s.res, r, format!("{r}")); }
                        });
                });
                egui::CollapsingHeader::new("Look").default_open(false).show(ui, |ui| {
                    ui.add(egui::Slider::new(&mut self.view.sun_elevation, -90.0..=270.0).text("time of day"));
                    ui.add(egui::Slider::new(&mut self.view.sun_azimuth, 0.0..=360.0).text("sun direction"));
                    ui.checkbox(&mut self.day_cycle, "day/night cycle");
                    ui.add(egui::Slider::new(&mut self.fog_mul, 0.0..=4.0).text("fog"));
                    ui.add(egui::Slider::new(&mut self.view.ambient, 0.0..=1.5).text("ambient light"));
                    ui.checkbox(&mut self.view.toon, "toon shading");
                    ui.checkbox(&mut self.vegetation, "trees and rocks");
                    let mut fov = self.view.fov.to_degrees();
                    if ui.add(egui::Slider::new(&mut fov, 40.0..=110.0).text("FOV")).changed() { self.view.fov = fov.to_radians(); }
                });
                egui::CollapsingHeader::new("Movement").default_open(false).show(ui, |ui| {
                    ui.add(egui::Slider::new(&mut self.walk_speed, 2.0..=20.0).text("walk speed"));
                    ui.add(egui::Slider::new(&mut self.fly_speed, 2.0..=5000.0).logarithmic(true).text("fly speed"));
                });
                egui::CollapsingHeader::new("Performance").default_open(false).show(ui, |ui| {
                    ui.checkbox(&mut self.auto_res, "auto resolution");
                    if self.auto_res { ui.add(egui::Slider::new(&mut self.target_fps, 20.0..=120.0).text("target FPS")); }
                    ui.add_enabled(!self.auto_res, egui::Slider::new(&mut self.render_scale, 1.0..=4.0).text("pixel size"));
                    ui.add(egui::Slider::new(&mut self.streamer.s.uploads_per_frame, 1..=32).text("uploads per frame"));
                    ui.add(egui::Slider::new(&mut self.streamer.s.max_jobs, 2..=64).text("build threads in flight"));
                    ui.add(egui::Slider::new(&mut self.streamer.s.max_tiles, 500..=20000).logarithmic(true).text("tile cache"));
                });
                egui::CollapsingHeader::new("World").default_open(false).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label("Seed");
                        ui.add(egui::DragValue::new(&mut self.seed));
                        if ui.button("New world").clicked() { self.streamer.reset(self.seed); self.spawn(); }
                    });
                    if ui.button("Back to spawn").clicked() { self.spawn(); }
                });
                ui.separator();
                ui.label(egui::RichText::new("WASD move - drag/arrows look - Space jump - Shift sprint - J fly").small().weak());
                ui.label(egui::RichText::new("Flying: Space/Shift up/down, scroll = speed").small().weak());
                if ui.button("Back to menu").clicked() { self.back_to_menu = true; }
            });
    }
}

impl eframe::App for OpenWorld {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let now = Instant::now();
        let dt = (now - self.last).as_secs_f32().min(0.1);
        self.last = now;
        self.fps = self.fps * 0.92 + (1.0 / dt.max(1e-4)) * 0.08;
        self.view.time += dt;
        if self.day_cycle {
            self.view.sun_elevation += 4.0 * dt;
            if self.view.sun_elevation > 270.0 { self.view.sun_elevation -= 360.0; }
        }
        self.movement(ctx, dt);

        if self.auto_res {
            if self.fps < self.target_fps * 0.9 { self.render_scale = (self.render_scale * 1.02).min(4.0); }
            else if self.fps > self.target_fps * 1.15 { self.render_scale = (self.render_scale * 0.99).max(1.0); }
        }

        egui::CentralPanel::default().frame(egui::Frame::none()).show(ctx, |ui| {
            let rect = ui.max_rect();
            let resp = ui.allocate_rect(rect, egui::Sense::click_and_drag());
            if resp.dragged() {
                let d = resp.drag_delta();
                self.view.yaw += d.x * 0.004;
                self.view.pitch = (self.view.pitch - d.y * 0.004).clamp(-1.5, 1.5);
            }
            let ppp = ctx.pixels_per_point();
            let size = [((rect.width() * ppp / self.render_scale) as u32).max(1),
                        ((rect.height() * ppp / self.render_scale) as u32).max(1)];
            let aspect = rect.width() / rect.height().max(1.0);
            self.view.fog = 2.6 / (self.streamer.s.view_km * 1000.0) * self.fog_mul;
            let chunks = self.streamer.update(&self.device, &self.view, aspect);
            gpu::draw(ui, rect, Frame { uniforms: self.view.uniforms(aspect), chunks, size, vegetation: self.vegetation });
            ui.painter().circle_filled(rect.center(), 2.5, egui::Color32::from_white_alpha(200));
        });

        self.panel(ctx);
        ctx.request_repaint();
    }
}
