use crate::camera::Camera;
use crate::math::Vec3;
use crate::physics::{self, Settings};
use crate::renderer;
use crate::scene::{Behavior, Light, Object, Scene, Shape};
use eframe::egui;
use std::time::Instant;

const EYE_HEIGHT: f32 = 1.5;
const PLAYER_RADIUS: f32 = 0.5;

#[derive(Default)]
struct Keys { w: bool, a: bool, s: bool, d: bool, space: bool, shift: bool,
              left: bool, right: bool, up: bool, down: bool, fire: bool, stream: bool }

pub struct EditorApp {
    scene: Scene,
    camera: Camera,
    selected: Option<usize>,
    playing: bool,
    backup: Option<(Scene, Camera)>,
    time: f32,
    score: u32,
    vel_y: f32,
    grounded: bool,
    texture: Option<egui::TextureHandle>,
    pixels: Vec<u8>,
    render_scale: f32,
    auto_res: bool,
    target_fps: f32,
    shadows: bool,
    bounces: u32,
    last_res: (usize, usize),
    phys: Settings,
    simulate_edit: bool,
    spawn_count: usize,
    spawn_radius: f32,
    shoot_speed: f32,
    seed: u32,
    file_name: String,
    status: String,
    last_frame: Instant,
    fps: f32, dock: egui_dock::DockState<dock::Tab>, history: history::History, bake: bake_ui::BakeState, player_mode: bool, player_title: Option<String>, tutorial_open: bool, autosave: autosave::Autosave, story_ui: story_ui::StoryUi, story_play: Option<story_play::StoryPlayer>, mouse_locked: bool, cursor_now: bool, story: crate::story::Story, cam_state: crate::editor_tools::CamState, gizmo: crate::editor_tools::Gizmo, runtime: Option<crate::scripting::Runtime>, code_ui: crate::code_ui::CodeUi, collab: crate::collab::Collab,
}

impl Default for EditorApp {
    fn default() -> Self {
        Self {
            scene: Scene::demo(),
            camera: Camera::new(Vec3::new(0.0, EYE_HEIGHT, 4.0)),
            selected: None, playing: false, backup: None,
            time: 0.0, score: 0, vel_y: 0.0, grounded: true,
            texture: None, pixels: Vec::new(),
            render_scale: 1.5, auto_res: true, target_fps: 40.0, shadows: true, bounces: 2,
            last_res: (0, 0),
            phys: Settings::default(), simulate_edit: true,
            spawn_count: 2000, spawn_radius: 0.2, shoot_speed: 25.0, seed: 0x1234_5678,
            file_name: "scene.json".into(), status: "Ready".into(),
            last_frame: Instant::now(), fps: 60.0, dock: dock::default_layout(), history: Default::default(), bake: Default::default(), player_mode: false, player_title: None, tutorial_open: false, autosave: Default::default(), story_ui: Default::default(), story_play: None, mouse_locked: false, cursor_now: false, story: Default::default(), cam_state: Default::default(), gizmo: Default::default(), runtime: None, code_ui: Default::default(), collab: Default::default(),
        }
    }
}

impl eframe::App for EditorApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let now = Instant::now();
        let dt = (now - self.last_frame).as_secs_f32().min(0.1);
        self.last_frame = now;
        self.fps = self.fps * 0.9 + (1.0 / dt.max(1e-4)) * 0.1;

        let keys = if ctx.wants_keyboard_input() { Keys::default() } else {
            ctx.input(|i| Keys {
                w: i.key_down(egui::Key::W), a: i.key_down(egui::Key::A),
                s: i.key_down(egui::Key::S), d: i.key_down(egui::Key::D),
                space: i.key_down(egui::Key::Space), shift: i.modifiers.shift,
                left: i.key_down(egui::Key::ArrowLeft), right: i.key_down(egui::Key::ArrowRight),
                up: i.key_down(egui::Key::ArrowUp), down: i.key_down(egui::Key::ArrowDown),
                fire: i.key_pressed(egui::Key::F), stream: i.key_down(egui::Key::G),
            })
        };

        if self.playing { self.look_keys(&keys, dt); } if let Some(rt) = &mut self.runtime { rt.update(ctx, &mut self.scene, &mut self.camera, dt); } if !self.player_mode { self.collab.update(&mut self.scene, self.playing, dt); }
        if self.playing { self.update_play(&keys, dt); if let Some(sp) = &mut self.story_play { sp.frame(ctx, &self.story, &mut self.scene, &mut self.camera, dt); } } else if !ctx.wants_keyboard_input() { crate::editor_tools::fly(ctx, &mut self.camera, &mut self.cam_state, dt); }
        if keys.fire && self.playing { self.shoot(1); }
        if keys.stream && self.playing { self.shoot(6); }

        if self.playing || self.simulate_edit {
            let player = if self.playing {
                Some((self.camera.position - Vec3::new(0.0, EYE_HEIGHT * 0.5, 0.0), PLAYER_RADIUS))
            } else { None };
            physics::step(&mut self.scene, &self.phys, player, dt);
        }

        if self.auto_res {
            if self.fps < self.target_fps * 0.9 {
                self.render_scale = (self.render_scale * 1.03).min(8.0);
            } else if self.fps > self.target_fps * 1.15 {
                self.render_scale = (self.render_scale * 0.98).max(1.0);
            }
        }

        self.mouse_look(ctx); if let Some(t) = self.player_title.take() { ctx.send_viewport_cmd(egui::ViewportCommand::Title(t)); } if !self.player_mode { self.menu_bar(ctx); self.tutorial_window(ctx); self.top_bar(ctx); }
        
        
        if self.player_mode { egui::CentralPanel::default().frame(egui::Frame::none()).show(ctx, |ui| self.viewport(ui)); } else { self.dock_ui(ctx); } crate::code_ui::window(ctx, &mut self.code_ui, &mut self.scene, self.runtime.as_ref(), self.playing); self.collab.window(ctx, &mut self.scene); if let Some(rt) = &self.runtime { crate::gameplay::draw_hud(ctx, rt); }
        self.bake_poll(); self.track_history(ctx); self.autosave_tick(); ctx.request_repaint();
    }
}

impl EditorApp {
    fn look_keys(&mut self, k: &Keys, dt: f32) {
        let t = 1.8 * dt;
        let cam = &mut self.camera;
        if k.left { cam.yaw -= t; }
        if k.right { cam.yaw += t; }
        if k.up { cam.pitch += t; }
        if k.down { cam.pitch -= t; }
        cam.pitch = cam.pitch.clamp(-1.5, 1.5);
    }

    fn fly_camera(&mut self, k: &Keys, dt: f32) {
        let cam = &mut self.camera;
        let sp = 5.0 * dt;
        let (f, r) = (cam.flat_forward(), cam.flat_right());
        if k.w { cam.position = cam.position + f * sp; }
        if k.s { cam.position = cam.position - f * sp; }
        if k.d { cam.position = cam.position + r * sp; }
        if k.a { cam.position = cam.position - r * sp; }
        if k.space { cam.position.y += sp; }
        if k.shift { cam.position.y -= sp; }
    }

    fn shoot(&mut self, n: usize) {
        let f = self.camera.forward();
        for _ in 0..n {
            let spread = Vec3::new(physics::rand(&mut self.seed) - 0.5,
                                   physics::rand(&mut self.seed) - 0.5,
                                   physics::rand(&mut self.seed) - 0.5) * 0.15;
            let dir = (f + spread).normalize();
            let b = physics::new_body(self.camera.position + f * 1.2, dir * self.shoot_speed,
                                      self.spawn_radius, &mut self.seed);
            self.scene.bodies.push(b);
        }
    }

    fn toggle_play(&mut self) {
        if self.playing {
            if let Some((s, c)) = self.backup.take() { self.scene = s; self.camera = c; }
            self.playing = false;
            self.status = "Stopped".into(); self.runtime = None; self.story_play = None;
        } else {
            self.backup = Some((self.scene.clone(), self.camera.clone()));
            self.playing = true;
            self.time = 0.0; self.score = 0; self.vel_y = 0.0;
            self.camera.position.y = EYE_HEIGHT;
            self.selected = None;
            self.status = "Playing - collect the orbs!".into(); self.runtime = Some(crate::scripting::Runtime::start(&mut self.scene, &mut self.camera)); self.story_play = Some(story_play::StoryPlayer::new(&self.story)); self.mouse_locked = true;
        }
    }

    fn update_play(&mut self, k: &Keys, dt: f32) {
        self.time += dt;
        let t = self.time;
        if let Some((base, _)) = &self.backup {
            for (obj, b) in self.scene.objects.iter_mut().zip(&base.objects) {
                let p = b.shape.position();
                match obj.behavior {
                    Behavior::None => {}
                    Behavior::Bob { height, speed } =>
                        obj.shape.set_position(p + Vec3::new(0.0, (t * speed).sin().abs() * height, 0.0)),
                    Behavior::Orbit { radius, speed } =>
                        obj.shape.set_position(p + Vec3::new((t * speed).cos() * radius, 0.0, (t * speed).sin() * radius)),
                }
            }
        }

        let cam = &mut self.camera;
        let (f, r) = (cam.flat_forward(), cam.flat_right());
        let mut mv = Vec3::default();
        if k.w { mv = mv + f; }
        if k.s { mv = mv - f; }
        if k.d { mv = mv + r; }
        if k.a { mv = mv - r; }
        cam.position = cam.position + mv * (5.0 * dt);

        if k.space && self.grounded { self.vel_y = 7.0; }
        self.grounded = false;
        self.vel_y -= 20.0 * dt;
        cam.position.y += self.vel_y * dt;
        if cam.position.y <= EYE_HEIGHT { cam.position.y = EYE_HEIGHT; self.vel_y = 0.0; self.grounded = true; }

        for obj in self.scene.objects.iter_mut().filter(|o| o.active) {
            if let Shape::Sphere { center, radius } = obj.shape {
                let body = cam.position - Vec3::new(0.0, EYE_HEIGHT * 0.5, 0.0);
                let d = body - center;
                let dist = d.length();
                let min = radius + PLAYER_RADIUS;
                if dist < min && dist > 1e-4 {
                    if obj.collectible { obj.active = false; self.score += 1; continue; }
                    let push = d * ((min - dist) / dist);
                    cam.position = cam.position + push;
                    if push.y > 0.0 && self.vel_y < 0.0 { self.vel_y = 0.0; self.grounded = true; }
                }
            }
        }

        crate::gameplay::collide_player(&mut self.camera.position, &self.scene, EYE_HEIGHT, PLAYER_RADIUS, &mut self.vel_y, &mut self.grounded); let total = self.scene.objects.iter().filter(|o| o.collectible).count();
        let left = self.scene.objects.iter().filter(|o| o.collectible && o.active).count();
        if total > 0 && left == 0 { self.status = "You collected everything!".into(); }
    }

    fn save(&mut self) { self.story.save_beside(std::path::Path::new(&self.file_name));
        let r = serde_json::to_string(&self.scene).map_err(|e| e.to_string())
            .and_then(|j| std::fs::write(&self.file_name, j).map_err(|e| e.to_string()));
        self.status = match r { Ok(_) => format!("Saved {}", self.file_name), Err(e) => format!("Save failed: {e}") };
    }

    fn load(&mut self) {
        let r = std::fs::read_to_string(&self.file_name).map_err(|e| e.to_string())
            .and_then(|s| serde_json::from_str::<Scene>(&s).map_err(|e| e.to_string()));
        match r {
            Ok(s) => { self.scene = s; self.story = crate::story::Story::load_beside(std::path::Path::new(&self.file_name)); self.selected = None; self.status = format!("Loaded {}", self.file_name); }
            Err(e) => self.status = format!("Load failed: {e}"),
        }
    }

    fn top_bar(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::top("top").show(ctx, |ui| {
            ui.horizontal(|ui| {
                if ui.button(if self.playing { "Stop" } else { "Play" }).clicked() { self.toggle_play(); } if ui.button("Code").clicked() { self.code_ui.open = !self.code_ui.open; } if ui.button("Team").clicked() { self.collab.open = !self.collab.open; }
                ui.separator();
                ui.add_enabled_ui(!self.playing, |ui| {
                    if ui.button("New").clicked() {
                        self.scene = Scene::default();
                        self.scene.objects.push(Object::plane("Floor", Vec3::default(), Vec3::new(0.0, 1.0, 0.0)));
                        self.scene.lights.push(Light { position: Vec3::new(5.0, 8.0, 0.0), intensity: 0.9 });
                        self.selected = None;
                    }
                    ui.label("File:");
                    ui.add(egui::TextEdit::singleline(&mut self.file_name).desired_width(140.0));
                    if ui.button("Save").clicked() { self.save(); }
                    if ui.button("Load").clicked() { self.load(); }
                });
                ui.separator();
                ui.label(format!("{:.0} FPS | {}x{} | {} bodies", self.fps, self.last_res.0, self.last_res.1, self.scene.bodies.len()));
                ui.separator();
                ui.label(&self.status);
            });
        });
    }

    fn scene_panel(&mut self, ctx: &egui::Context) {
        crate::ui::side("scene", false).default_width(240.0).show(ctx, |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| {
                ui.heading("Scene");
                ui.add_enabled_ui(!self.playing, |ui| {
                    let mut spawn = self.camera.position + self.camera.flat_forward() * 4.0;
                    spawn.y = 0.7;
                    ui.horizontal_wrapped(|ui| {
                        if ui.button("+ Sphere").clicked() {
                            self.scene.objects.push(Object::sphere("Sphere", spawn, 0.7, Vec3::new(0.8, 0.8, 0.8), 0.0));
                            self.selected = Some(self.scene.objects.len() - 1);
                        }
                        if ui.button("+ Orb").clicked() {
                            let mut o = Object::sphere("Orb", spawn, 0.35, Vec3::new(1.0, 0.85, 0.1), 0.3);
                            o.collectible = true;
                            o.behavior = Behavior::Bob { height: 0.4, speed: 3.0 };
                            self.scene.objects.push(o);
                            self.selected = Some(self.scene.objects.len() - 1);
                        }
                        if ui.button("+ Wall").clicked() {
                            let mut o = Object::plane("Wall", spawn, -self.camera.flat_forward());
                            o.material.checker = false;
                            o.material.color = Vec3::new(0.6, 0.6, 0.8);
                            self.scene.objects.push(o);
                            self.selected = Some(self.scene.objects.len() - 1);
                        }
                    });
                    ui.separator();
                    let mut clicked = None;
                    for (i, obj) in self.scene.objects.iter().enumerate() {
                        if ui.selectable_label(self.selected == Some(i), &obj.name).clicked() { clicked = Some(i); }
                    }
                    if clicked.is_some() { self.selected = clicked; }

                    ui.separator();
                    ui.heading("Point lights");
                    let mut remove = None;
                    for (i, l) in self.scene.lights.iter_mut().enumerate() {
                        ui.push_id(i, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(format!("Light {}", i + 1));
                                if ui.small_button("remove").clicked() { remove = Some(i); }
                            });
                            vec3_ui(ui, "pos", &mut l.position, 0.1);
                            ui.add(egui::Slider::new(&mut l.intensity, 0.0..=2.0).text("intensity"));
                        });
                    }
                    if let Some(i) = remove { self.scene.lights.remove(i); }
                    if ui.button("+ Light").clicked() {
                        self.scene.lights.push(Light { position: self.camera.position + Vec3::new(0.0, 3.0, 0.0), intensity: 0.6 });
                    }
                });

                ui.separator();
                crate::style::ui(ui, &mut self.scene, &mut self.camera); ui.separator(); crate::lighting::ui(ui, &mut self.scene.env, &self.camera); ui.separator(); self.physics_ui(ui);

                ui.separator();
                ui.heading("Render");
                ui.checkbox(&mut self.auto_res, "auto resolution");
                if self.auto_res {
                    ui.add(egui::Slider::new(&mut self.target_fps, 15.0..=120.0).text("target FPS"));
                }
                ui.add_enabled(!self.auto_res, egui::Slider::new(&mut self.render_scale, 1.0..=8.0).text("pixel size"));
                ui.checkbox(&mut self.shadows, "shadows");
                ui.add(egui::Slider::new(&mut self.bounces, 0..=6).text("reflection bounces"));
                let mut fov = self.camera.fov.to_degrees();
                if ui.add(egui::Slider::new(&mut fov, 30.0..=110.0).text("FOV")).changed() {
                    self.camera.fov = fov.to_radians();
                }

                ui.separator();
                ui.label("WASD: move\nArrows / right-drag: look\nSpace/Shift: up/down (edit)\nSpace: jump (play)\nF: shoot ball, G: hold to spray\nLeft-click: select object");
            });
        });
    }

    fn physics_ui(&mut self, ui: &mut egui::Ui) {
        ui.heading("Rigid bodies");
        ui.add(egui::Slider::new(&mut self.spawn_count, 1..=100_000).logarithmic(true).text("count"));
        ui.add(egui::Slider::new(&mut self.spawn_radius, 0.05..=1.0).text("radius"));
        let mut base = self.camera.position + self.camera.flat_forward() * 8.0;
        base.y = 0.0;
        ui.horizontal_wrapped(|ui| {
            if ui.button("Spawn pile").clicked() {
                physics::spawn_block(&mut self.scene.bodies, base, self.spawn_count, self.spawn_radius, 2.1, &mut self.seed);
            }
            if ui.button("Spawn rain").clicked() {
                physics::spawn_block(&mut self.scene.bodies, base + Vec3::new(0.0, 8.0, 0.0),
                                     self.spawn_count, self.spawn_radius, 3.0, &mut self.seed);
            }
            if ui.button("Clear").clicked() { self.scene.bodies.clear(); }
        });
        ui.checkbox(&mut self.simulate_edit, "simulate in edit mode");
        let p = &mut self.phys;
        ui.add(egui::Slider::new(&mut p.gravity, 0.0..=30.0).text("gravity"));
        ui.add(egui::Slider::new(&mut p.substeps, 1..=10).text("substeps"));
        ui.add(egui::Slider::new(&mut p.iterations, 1..=8).text("solver iterations"));
        ui.add(egui::Slider::new(&mut p.friction, 0.0..=10.0).text("friction"));
        ui.add(egui::Slider::new(&mut p.bounce, 0.0..=1.0).text("bounciness"));
        ui.add(egui::Slider::new(&mut p.arena, 5.0..=200.0).text("arena size"));
        ui.add(egui::Slider::new(&mut self.shoot_speed, 5.0..=80.0).text("shoot speed"));
    }

    fn inspector_panel(&mut self, ui: &mut egui::Ui) {
        ui.vertical(|ui| {
            ui.heading("Inspector");
            let Some(i) = self.selected.filter(|&i| i < self.scene.objects.len()) else {
                ui.label("Nothing selected.\nClick an object in the viewport\nor in the scene list.");
                return;
            };
            let (mut delete, mut duplicate) = (false, false);
            ui.add_enabled_ui(!self.playing, |ui| {
                let obj = &mut self.scene.objects[i];
                ui.horizontal(|ui| { ui.label("Name"); ui.text_edit_singleline(&mut obj.name); });
                ui.separator();
                match &mut obj.shape {
                    Shape::Sphere { center, radius } => {
                        ui.strong("Sphere");
                        vec3_ui(ui, "pos", center, 0.05);
                        ui.horizontal(|ui| {
                            ui.label("radius");
                            ui.add(egui::DragValue::new(radius).speed(0.02).range(0.05..=100.0));
                        });
                    }
                    Shape::Cuboid { center, size } => { ui.strong("Box"); vec3_ui(ui, "pos", center, 0.05); vec3_ui(ui, "size", size, 0.05); } Shape::Plane { point, normal } => {
                        ui.strong("Plane");
                        vec3_ui(ui, "point", point, 0.05);
                        if vec3_ui(ui, "normal", normal, 0.02) {
                            *normal = if normal.length() > 1e-4 { normal.normalize() } else { Vec3::new(0.0, 1.0, 0.0) };
                        }
                    }
                }
                ui.separator();
                vec3_ui(ui, "rotation °", &mut obj.rotation, 0.5); ui.separator(); ui.strong("Material");
                let m = &mut obj.material;
                let mut c = [m.color.x, m.color.y, m.color.z];
                ui.horizontal(|ui| {
                    ui.label("color");
                    if ui.color_edit_button_rgb(&mut c).changed() { m.color = Vec3::new(c[0], c[1], c[2]); }
                });
                ui.add(egui::Slider::new(&mut m.reflectivity, 0.0..=1.0).text("reflective"));
                ui.checkbox(&mut m.checker, "checker pattern");
                ui.separator();
                ui.strong("Gameplay");
                ui.checkbox(&mut obj.collectible, "collectible");
                ui.horizontal(|ui| {
                    if ui.selectable_label(obj.behavior == Behavior::None, "Static").clicked() {
                        obj.behavior = Behavior::None;
                    }
                    if ui.selectable_label(matches!(obj.behavior, Behavior::Bob { .. }), "Bob").clicked()
                        && !matches!(obj.behavior, Behavior::Bob { .. }) {
                        obj.behavior = Behavior::Bob { height: 1.0, speed: 2.0 };
                    }
                    if ui.selectable_label(matches!(obj.behavior, Behavior::Orbit { .. }), "Orbit").clicked()
                        && !matches!(obj.behavior, Behavior::Orbit { .. }) {
                        obj.behavior = Behavior::Orbit { radius: 1.5, speed: 1.0 };
                    }
                });
                match &mut obj.behavior {
                    Behavior::None => {}
                    Behavior::Bob { height, speed } => {
                        ui.add(egui::Slider::new(height, 0.0..=5.0).text("height"));
                        ui.add(egui::Slider::new(speed, 0.0..=10.0).text("speed"));
                    }
                    Behavior::Orbit { radius, speed } => {
                        ui.add(egui::Slider::new(radius, 0.0..=10.0).text("radius"));
                        ui.add(egui::Slider::new(speed, -5.0..=5.0).text("speed"));
                    }
                }
                ui.separator();
                ui.horizontal(|ui| {
                    if ui.button("Duplicate").clicked() { duplicate = true; }
                    if ui.button("Delete").clicked() { delete = true; }
                });
            });
            if duplicate {
                let mut o = self.scene.objects[i].clone();
                o.name.push_str(" copy");
                let p = o.shape.position();
                o.shape.set_position(p + Vec3::new(1.5, 0.0, 0.0));
                self.scene.objects.push(o);
                self.selected = Some(self.scene.objects.len() - 1);
            }
            if delete { self.scene.objects.remove(i); self.selected = None; }
        });
    }

    fn viewport(&mut self, ui: &mut egui::Ui) { let ctx = &ui.ctx().clone();
        ui.vertical(|ui| {
            let size = ui.available_size();
            let ppp = ctx.pixels_per_point();
            let w = ((size.x * ppp / self.render_scale) as usize).max(8);
            let h = ((size.y * ppp / self.render_scale) as usize).max(8);
            self.last_res = (w, h);
            self.pixels.resize(w * h * 4, 0);

            let sel = if self.playing { None } else { self.selected };
            match (self.bake.use_baked, self.bake.lm.clone()) { (true, Some(lm)) => crate::bake::render(&self.scene, &self.camera, &lm, &mut self.pixels, w, h), _ => renderer::render(&self.scene, &self.camera, &mut self.pixels, w, h, sel, self.bounces, self.shadows) }

            let (image, uv) = crate::editor_tools::pad_image(&self.pixels, w, h);
            let opts = egui::TextureOptions::LINEAR;
            match &mut self.texture {
                Some(t) => t.set(image, opts),
                None => self.texture = Some(ctx.load_texture("viewport", image, opts)),
            }
            let tex_id = self.texture.as_ref().unwrap().id();
            let response = ui.add(egui::Image::new((tex_id, size)).uv(uv).fit_to_exact_size(size)
                .sense(egui::Sense::click_and_drag())); let gizmo_busy = !self.playing && crate::editor_tools::viewport(ui, &response, &mut self.camera, &mut self.cam_state, &mut self.gizmo, &mut self.scene, &mut self.selected);

            if response.dragged_by(egui::PointerButton::Secondary) || (response.dragged_by(egui::PointerButton::Primary) && ui.input(|i| i.modifiers.ctrl)) {
                let d = response.drag_delta();
                self.camera.yaw += d.x * 0.005;
                self.camera.pitch = (self.camera.pitch - d.y * 0.005).clamp(-1.5, 1.5);
            }
            if response.clicked() && self.playing { self.mouse_locked = true; } if response.clicked() && !self.playing && !gizmo_busy {
                if let Some(pos) = response.interact_pointer_pos() {
                    let local = pos - response.rect.min;
                    let px = ((local.x / response.rect.width()) * w as f32) as usize;
                    let py = ((local.y / response.rect.height()) * h as f32) as usize;
                    let ray = self.camera.ray_for_pixel(px.min(w - 1), py.min(h - 1), w, h);
                    self.selected = self.scene.pick(&ray);
                }
            }

            let painter = ui.painter();
            let corner = response.rect.left_top() + egui::vec2(12.0, 12.0);
            if self.playing {
                painter.circle_filled(response.rect.center(), 3.0, egui::Color32::WHITE);
                painter.text(corner, egui::Align2::LEFT_TOP, format!("Score: {}", self.score),
                    egui::FontId::proportional(24.0), egui::Color32::WHITE);
            } else {
                painter.text(corner, egui::Align2::LEFT_TOP, "EDIT MODE",
                    egui::FontId::proportional(16.0), egui::Color32::from_rgb(255, 160, 40));
            }
        });
    }
}

fn vec3_ui(ui: &mut egui::Ui, label: &str, v: &mut Vec3, speed: f32) -> bool {
    ui.horizontal(|ui| {
        ui.label(label);
        let a = ui.add(egui::DragValue::new(&mut v.x).speed(speed).prefix("x ")).changed();
        let b = ui.add(egui::DragValue::new(&mut v.y).speed(speed).prefix("y ")).changed();
        let c = ui.add(egui::DragValue::new(&mut v.z).speed(speed).prefix("z ")).changed();
        a || b || c
    })
    .inner
}

impl EditorApp {
    pub fn open_project(scene_path: &std::path::Path) -> Self {
        let mut e = EditorApp::default();
        e.file_name = scene_path.to_string_lossy().to_string().into();
        if let Ok(s) = std::fs::read_to_string(scene_path) {
            match serde_json::from_str::<crate::scene::Scene>(&s) {
                Ok(sc) => { e.scene = sc; e.story = crate::story::Story::load_beside(scene_path); e.bake.lm = crate::bake::load(scene_path).map(std::sync::Arc::new); }
                Err(err) => eprintln!("Could not load {}: {err}", scene_path.display()),
            }
        }
        e
    }
}
mod dock;
mod menubar;
mod history;
mod story_ui;
mod story_play;
mod mouselook;
mod autosave;
mod tutorial_ui;
mod player;
mod bake_ui;
