// Mac-style menu bar with Cmd shortcuts
use super::dock::{layout, Tab};
use super::EditorApp;
use crate::camera::Projection;
use crate::editor_tools::Mode;
use crate::math::Vec3;
use crate::scene::{Light, Object, Scene};
use eframe::egui::{self, Key, KeyboardShortcut, Modifiers};

fn sc(m: Modifiers, k: Key) -> KeyboardShortcut {
    KeyboardShortcut::new(m, k)
}

fn item(ui: &mut egui::Ui, ctx: &egui::Context, label: &str, s: &KeyboardShortcut) -> bool {
    ui.add(egui::Button::new(label).shortcut_text(ctx.format_shortcut(s))).clicked()
}

const TAB_KEYS: [Key; 9] = [
    Key::Num1, Key::Num2, Key::Num3, Key::Num4, Key::Num5,
    Key::Num6, Key::Num7, Key::Num8, Key::Num9,
];

impl EditorApp {
    fn open_tab(&mut self, t: Tab) {
        match self.dock.find_tab(&t) {
            Some(loc) => self.dock.set_active_tab(loc),
            None => self.dock.push_to_focused_leaf(t),
        }
    }

    fn new_scene(&mut self) {
        self.scene = Scene::default();
        let floor = Object::plane("Floor", Vec3::default(), Vec3::new(0.0, 1.0, 0.0));
        self.scene.objects.push(floor);
        self.scene.lights.push(Light { position: Vec3::new(5.0, 8.0, 0.0), intensity: 0.9 });
        self.selected = None;
    }

    fn duplicate_selected(&mut self) {
        let Some(i) = self.selected.filter(|&i| i < self.scene.objects.len()) else { return };
        let mut o = self.scene.objects[i].clone();
        o.name.push_str(" copy");
        let p = o.shape.position();
        o.shape.set_position(p + Vec3::new(1.0, 0.0, 0.0));
        self.scene.objects.push(o);
        self.selected = Some(self.scene.objects.len() - 1);
    }

    fn delete_selected(&mut self) {
        if let Some(i) = self.selected.filter(|&i| i < self.scene.objects.len()) {
            self.scene.objects.remove(i);
            self.selected = None;
        }
    }

    pub(super) fn menu_bar(&mut self, ctx: &egui::Context) {
        let cmd = Modifiers::COMMAND;
        let s_new = sc(cmd, Key::N);
        let s_save = sc(cmd, Key::S);
        let s_open = sc(cmd, Key::O);
        let s_play = sc(cmd, Key::P);
        let s_dup = sc(cmd, Key::D);
        let s_code = sc(cmd, Key::J);
        let s_team = sc(cmd, Key::T);

        // Keyboard shortcuts
        let pressed = |s: &KeyboardShortcut| ctx.input_mut(|i| i.consume_shortcut(s));
        if pressed(&s_save) && !self.playing { self.save(); }
        if pressed(&s_open) && !self.playing { self.load(); }
        if pressed(&s_new) && !self.playing { self.new_scene(); }
        if pressed(&s_play) { self.toggle_play(); }
        if pressed(&s_dup) && !self.playing { self.duplicate_selected(); }
        if pressed(&s_code) { self.code_ui.open = !self.code_ui.open; }
        if pressed(&s_team) { self.collab.open = !self.collab.open; }
        for (n, k) in TAB_KEYS.iter().enumerate() {
            if pressed(&sc(cmd, *k)) { self.open_tab(Tab::ALL[n]); }
        }
        if !ctx.wants_keyboard_input() && ctx.input(|i| i.key_pressed(Key::Escape)) {
            self.selected = None;
        }

        egui::TopBottomPanel::top("menu_bar").show(ctx, |ui| {
            egui::menu::bar(ui, |ui| {
                ui.menu_button("File", |ui| { ui.checkbox(&mut self.autosave.on, "Autosave"); ui.separator();
                    ui.add_enabled_ui(!self.playing, |ui| {
                        if item(ui, ctx, "New scene", &s_new) { self.new_scene(); ui.close_menu(); }
                        if item(ui, ctx, "Save", &s_save) { self.save(); ui.close_menu(); }
                        if item(ui, ctx, "Reload from disk", &s_open) { self.load(); ui.close_menu(); }
                    });
                    ui.separator();
                    if ui.button("Show in Finder").clicked() {
                        let p = std::path::Path::new(&self.file_name);
                        let dir = p.parent().filter(|d| !d.as_os_str().is_empty()).unwrap_or(std::path::Path::new("."));
                        let _ = std::process::Command::new("open").arg(dir).spawn();
                        ui.close_menu();
                    }
                });
                ui.menu_button("Edit", |ui| { if ui.add(egui::Button::new("Undo").shortcut_text("⌘Z")).clicked() { self.undo(); ui.close_menu(); } if ui.add(egui::Button::new("Redo").shortcut_text("⇧⌘Z")).clicked() { self.redo(); ui.close_menu(); } ui.separator();
                    ui.add_enabled_ui(!self.playing && self.selected.is_some(), |ui| {
                        if item(ui, ctx, "Duplicate", &s_dup) { self.duplicate_selected(); ui.close_menu(); }
                        if ui.add(egui::Button::new("Delete").shortcut_text("⌫")).clicked() {
                            self.delete_selected();
                            ui.close_menu();
                        }
                        if ui.add(egui::Button::new("Deselect").shortcut_text("Esc")).clicked() {
                            self.selected = None;
                            ui.close_menu();
                        }
                    });
                });
                ui.menu_button("View", |ui| {
                    ui.label("Camera");
                    for p in Projection::ALL {
                        if ui.radio(self.camera.projection == p, p.name()).clicked() {
                            self.camera.projection = p;
                        }
                    }
                    ui.separator();
                    ui.radio_value(&mut self.gizmo.mode, Mode::Move, "Move tool (W)");
                    ui.radio_value(&mut self.gizmo.mode, Mode::Rotate, "Rotate tool (E)"); ui.radio_value(&mut self.gizmo.mode, Mode::Scale, "Scale tool (R)");
                    ui.checkbox(&mut self.gizmo.snap, "Snap to grid (or hold Cmd)");
                    ui.separator();
                    ui.checkbox(&mut self.cam_state.trackpad, "Trackpad gestures");
                });
                ui.menu_button("Window", |ui| {
                    for (n, t) in Tab::ALL.iter().enumerate() {
                        let open = self.dock.find_tab(t).is_some();
                        let b = egui::Button::new(t.name()).selected(open)
                            .shortcut_text(ctx.format_shortcut(&sc(cmd, TAB_KEYS[n])));
                        if ui.add(b).clicked() { self.open_tab(*t); ui.close_menu(); }
                    }
                    ui.separator();
                    if item(ui, ctx, "Code", &s_code) { self.code_ui.open = !self.code_ui.open; ui.close_menu(); }
                    if item(ui, ctx, "Team (Git sync)", &s_team) { self.collab.open = !self.collab.open; ui.close_menu(); }
                    ui.separator();
                    if ui.button("Reset layout").clicked() { self.dock = layout(); ui.close_menu(); }
                });
                ui.menu_button("Play", |ui| {
                    let label = if self.playing { "Stop" } else { "Play" };
                    if item(ui, ctx, label, &s_play) { self.toggle_play(); ui.close_menu(); }
                });
                ui.menu_button("Help", |ui| {
                    if ui.button("Controls").clicked() { self.open_tab(Tab::Help); ui.close_menu(); } if ui.button("Check for updates").clicked() { crate::updater::check_now(true); ui.close_menu(); } if ui.button("Tutorial: lever, door, cake").clicked() { self.tutorial_open = !self.tutorial_open; ui.close_menu(); }
                    ui.separator();
                    ui.label("Trackpad: two fingers orbit");
                    ui.label("Shift + two fingers: pan");
                    ui.label("Pinch or Cmd + two fingers: zoom");
                    ui.label("Ctrl + drag: look, Ctrl + WASD: fly");
                });
            });
        });
    }
}
