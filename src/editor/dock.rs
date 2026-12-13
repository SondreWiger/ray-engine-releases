// Dockable editor tabs (drag, split, close, reopen). Layout saved to editor_layout.json
use super::{vec3_ui, EditorApp};
use crate::math::Vec3;
use crate::scene::{Behavior, Light, Object, Shape};
use eframe::egui;
use egui_dock::{DockArea, DockState, NodeIndex};
use serde::{Deserialize, Serialize};
use std::sync::Mutex;

const FILE: &str = "editor_layout.json";
static LAST: Mutex<String> = Mutex::new(String::new());

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Tab {
    Viewport,
    Hierarchy,
    Inspector,
    Lighting,
    Style,
    Physics,
    Render,
    Story,
    Help,
}

impl Tab {
    pub const ALL: [Tab; 9] = [
        Tab::Viewport, Tab::Hierarchy, Tab::Inspector, Tab::Lighting, Tab::Style,
        Tab::Physics, Tab::Render, Tab::Story, Tab::Help,
    ];
    pub fn name(self) -> &'static str {
        match self {
            Tab::Viewport => "Viewport",
            Tab::Hierarchy => "Hierarchy",
            Tab::Inspector => "Inspector",
            Tab::Lighting => "Lighting",
            Tab::Style => "Style",
            Tab::Physics => "Physics",
            Tab::Render => "Render",
            Tab::Story => "Story",
            Tab::Help => "Help",
        }
    }
}

pub fn layout() -> DockState<Tab> {
    let mut d = DockState::new(vec![Tab::Viewport]);
    let s = d.main_surface_mut();
    let [center, _left] = s.split_left(NodeIndex::root(), 0.2, vec![Tab::Hierarchy, Tab::Help]);
    let [_center, right] = s.split_right(center, 0.75, vec![Tab::Inspector, Tab::Lighting, Tab::Style]);
    let _ = s.split_below(right, 0.6, vec![Tab::Physics, Tab::Render, Tab::Story]);
    d
}

pub fn default_layout() -> DockState<Tab> {
    if let Ok(s) = std::fs::read_to_string(FILE) {
        if let Ok(d) = serde_json::from_str::<DockState<Tab>>(&s) {
            return d;
        }
    }
    layout()
}

fn save_if_changed(d: &DockState<Tab>) {
    if let Ok(s) = serde_json::to_string(d) {
        let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
        if *last != s {
            let _ = std::fs::write(FILE, &s);
            *last = s;
        }
    }
}

struct Viewer<'a> {
    app: &'a mut EditorApp,
}

impl egui_dock::TabViewer for Viewer<'_> {
    type Tab = Tab;

    fn title(&mut self, tab: &mut Tab) -> egui::WidgetText {
        tab.name().into()
    }

    fn closeable(&mut self, tab: &mut Tab) -> bool {
        *tab != Tab::Viewport
    }

    fn clear_background(&self, tab: &Tab) -> bool {
        *tab != Tab::Viewport
    }

    fn scroll_bars(&self, tab: &Tab) -> [bool; 2] {
        match tab {
            Tab::Viewport => [false, false],
            _ => [false, true],
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, tab: &mut Tab) {
        let app = &mut *self.app;
        match tab {
            Tab::Viewport => app.viewport(ui),
            Tab::Hierarchy => hierarchy(app, ui),
            Tab::Inspector => app.inspector_panel(ui),
            Tab::Lighting => { crate::lighting::ui(ui, &mut app.scene.env, &app.camera); }
            Tab::Style => { crate::style::ui(ui, &mut app.scene, &mut app.camera); }
            Tab::Physics => app.physics_ui(ui),
            Tab::Render => render_tab(app, ui),
            Tab::Story => {
                super::story_ui::show(ui, &mut app.story, &mut app.story_ui, &app.scene, &app.camera);
            }
            Tab::Help => help(ui),
        }
    }
}

impl EditorApp {
    pub(super) fn dock_ui(&mut self, ctx: &egui::Context) {
        let mut dock = std::mem::replace(&mut self.dock, DockState::new(vec![Tab::Viewport]));
        let style = egui_dock::Style::from_egui(ctx.style().as_ref());
        DockArea::new(&mut dock).style(style).show(ctx, &mut Viewer { app: self });
        self.dock = dock;
        save_if_changed(&self.dock);
    }
}

fn hierarchy(app: &mut EditorApp, ui: &mut egui::Ui) {
    ui.add_enabled_ui(!app.playing, |ui| {
        let mut spawn = app.camera.position + app.camera.flat_forward() * 4.0;
        spawn.y = 0.7;
        ui.horizontal_wrapped(|ui| {
            if ui.button("+ Box").clicked() {
                let o = Object::cuboid("Box", spawn, Vec3::new(1.0, 1.0, 1.0), Vec3::new(0.8, 0.8, 0.8));
                app.scene.objects.push(o);
                app.selected = Some(app.scene.objects.len() - 1);
            }
            if ui.button("+ Sphere").clicked() {
                let o = Object::sphere("Sphere", spawn, 0.7, Vec3::new(0.8, 0.8, 0.8), 0.0);
                app.scene.objects.push(o);
                app.selected = Some(app.scene.objects.len() - 1);
            }
            if ui.button("+ Orb").clicked() {
                let mut o = Object::sphere("Orb", spawn, 0.35, Vec3::new(1.0, 0.85, 0.1), 0.3);
                o.collectible = true;
                o.behavior = Behavior::Bob { height: 0.4, speed: 3.0 };
                app.scene.objects.push(o);
                app.selected = Some(app.scene.objects.len() - 1);
            }
            if ui.button("+ Light").clicked() {
                let p = app.camera.position + Vec3::new(0.0, 3.0, 0.0);
                app.scene.lights.push(Light { position: p, intensity: 0.6 });
            }
        });
        ui.separator();
        let mut clicked = None;
        for (i, o) in app.scene.objects.iter().enumerate() {
            let kind = match o.shape {
                Shape::Sphere { .. } => "sphere",
                Shape::Cuboid { .. } => "box",
                Shape::Plane { .. } => "plane",
            };
            let text = egui::RichText::new(format!("{}  ", o.name));
            ui.horizontal(|ui| {
                if ui.selectable_label(app.selected == Some(i), text).clicked() { clicked = Some(i); }
                ui.label(egui::RichText::new(kind).small().weak());
            });
        }
        if clicked.is_some() { app.selected = clicked; }
        ui.separator();
        ui.strong("Point lights");
        let mut remove = None;
        for (i, l) in app.scene.lights.iter_mut().enumerate() {
            ui.push_id(i, |ui| {
                ui.horizontal(|ui| {
                    ui.label(format!("Light {}", i + 1));
                    if ui.small_button("remove").clicked() { remove = Some(i); }
                });
                vec3_ui(ui, "pos", &mut l.position, 0.1);
                ui.add(egui::Slider::new(&mut l.intensity, 0.0..=2.0).text("intensity"));
            });
        }
        if let Some(i) = remove { app.scene.lights.remove(i); }
    });
}

fn render_tab(app: &mut EditorApp, ui: &mut egui::Ui) { super::bake_ui::panel(app, ui); ui.separator(); ui.heading("Live ray tracing");
    ui.checkbox(&mut app.auto_res, "auto resolution");
    if app.auto_res {
        ui.add(egui::Slider::new(&mut app.target_fps, 15.0..=120.0).text("target FPS"));
    }
    ui.add_enabled(!app.auto_res, egui::Slider::new(&mut app.render_scale, 1.0..=8.0).text("pixel size"));
    ui.checkbox(&mut app.shadows, "shadows");
    ui.add(egui::Slider::new(&mut app.bounces, 0..=6).text("reflection bounces"));
    let mut fov = app.camera.fov.to_degrees();
    if ui.add(egui::Slider::new(&mut fov, 30.0..=110.0).text("FOV")).changed() {
        app.camera.fov = fov.to_radians();
    }
}

fn help(ui: &mut egui::Ui) {
    ui.heading("Editor controls");
    for line in [
        "Right mouse + WASD: fly (Q/E down/up, Shift faster, scroll = speed)",
        "Right mouse drag: look around",
        "Middle mouse drag: pan",
        "Alt + left drag or two fingers: orbit (press F first to orbit the selected object)",
        "Scroll: zoom",
        "F: focus on the selected object",
        "W: move tool, R: scale tool, hold Cmd to snap",
        "Arrow keys / Page Up / Page Down: nudge",
        "Delete: delete, Cmd+D: duplicate",
        "",
        "Play mode: WASD move, Space jump, E interact, F shoot",
        "",
        "Tabs: drag a tab title to move or split it. Reopen closed tabs from the Tabs bar.",
    ] {
        if line.is_empty() { ui.add_space(6.0); } else { ui.label(line); }
    }
}
