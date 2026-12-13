mod bvh;
mod camera;
mod code_ui;
mod collab;
mod editor;
mod farm; mod gameplay;
mod grid;
mod lighting;
mod math;
mod nodes;
mod physics;
mod renderer;
mod scene;
mod scripting;
mod space;
mod style;
mod ui;
mod world;

use eframe::egui;
use eframe::egui_wgpu;
use eframe::App;

enum Screen {
    Menu,
    Editor(Box<editor::EditorApp>),
    Farm(Box<farm::FarmGame>),
    World(Box<world::app::OpenWorld>),
    Space(Box<space::app::SpaceDemo>),
}

struct Root { screen: Screen, gpu: Option<egui_wgpu::RenderState> }

fn old_menu(ctx: &egui::Context, gpu: &Option<egui_wgpu::RenderState>) -> Option<Screen> {
    let mut next = None;
    egui::CentralPanel::default().frame(egui::Frame::none()).show(ctx, |ui| {
        let rect = ui.max_rect();
        let v = ui.visuals().clone();
        let accent = ui::accent();
        ui::widgets::gradient(ui, rect, ui::theme::mix(v.panel_fill, accent, 0.12), v.extreme_bg_color);
        ui.vertical_centered(|ui| {
            ui.add_space(rect.height() * 0.14);
            ui.label(egui::RichText::new("RAY ENGINE").size(54.0).strong().color(accent));
            ui.label(egui::RichText::new("Build worlds. Script them. Play together.").size(16.0).color(v.weak_text_color()));
            ui.add_space(34.0);
            if ui::widgets::card(ui, "Explore: Open World", "Endless streamed terrain, drawn on the GPU",
                                 egui::Color32::from_rgb(80, 170, 255), gpu.is_some()).clicked() {
                if let Some(rs) = gpu { next = Some(Screen::World(Box::new(world::app::OpenWorld::new(rs)))); }
            }
            ui.add_space(10.0);
            if ui::widgets::card(ui, "Play: Cozy Farm", "Isometric farming demo with crops, shop and characters",
                                 egui::Color32::from_rgb(150, 200, 90), true).clicked() {
                next = Some(Screen::Farm(Box::new(farm::FarmGame::default())));
            }
            ui.add_space(10.0);
            if ui::widgets::card(ui, "Open Editor", "Scenes, physics, lighting, styles, scripts and team sync",
                                 egui::Color32::from_rgb(255, 150, 80), true).clicked() {
                next = Some(Screen::Editor(Box::new(editor::EditorApp::default())));
            }
            ui.add_space(22.0);
            if ui.button("Appearance   Cmd + ,").clicked() { ui::toggle_settings(); }
            if gpu.is_none() { ui.label(egui::RichText::new("GPU not available - open world disabled").weak()); }
        });
        ui.painter().text(rect.right_bottom() - egui::vec2(14.0, 12.0), egui::Align2::RIGHT_BOTTOM, "v0.7",
                          egui::FontId::proportional(12.0), v.weak_text_color());
    });
    next
}

impl App for Root {
    fn update(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        GRAVE.with(|g| g.borrow_mut().clear()); ui::apply(ctx);
        let mut next: Option<Screen> = None;
        let gpu = self.gpu.clone();
        match &mut self.screen {
            Screen::Menu => next = menu(ctx, &gpu),
            Screen::Editor(e) => {
                e.update(ctx, frame);
                egui::Area::new(egui::Id::new("to_menu"))
                    .anchor(egui::Align2::RIGHT_BOTTOM, [-12.0, -12.0])
                    .show(ctx, |ui| { if !e.is_player() && ui.button("Back to menu").clicked() { next = Some(Screen::Menu); } });
            }
            Screen::Farm(f) => {
                f.update(ctx, frame);
                if f.back_to_menu { next = Some(Screen::Menu); }
            }
            Screen::World(w) => {
                w.update(ctx, frame);
                if w.back_to_menu { next = Some(Screen::Menu); }
            }
            Screen::Space(s) => {
                s.update(ctx, frame);
                if s.back_to_menu { next = Some(Screen::Menu); }
            }
        }
        ui::overlay(ctx); projects::overlay(ctx); updater::ui(ctx);
        if let Some(s) = next { GRAVE.with(|g| g.borrow_mut().push(std::mem::replace(&mut self.screen, s))); }
    }
}

fn main() -> Result<(), eframe::Error> { app_home();
    let options = eframe::NativeOptions {
        renderer: eframe::Renderer::Wgpu,
        viewport: egui::ViewportBuilder::default().with_inner_size([1400.0, 850.0]).with_title("Ray Engine"),
        ..Default::default()
    };
    eframe::run_native("Ray Engine", options,
        Box::new(|cc| {
            // RAY_START=space opens the orbit demo directly (handy for set-ups with screens attached)
            let screen = match (std::env::var("RAY_START").as_deref(), &cc.wgpu_render_state) {
                (Ok("space"), Some(rs)) => Screen::Space(Box::new(space::app::SpaceDemo::new(rs))),
                _ => start_screen(),
            };
            Ok(Box::new(Root { screen, gpu: cc.wgpu_render_state.clone() }))
        }))
}
mod projects;

#[allow(dead_code)]
fn menu(ctx: &eframe::egui::Context, gpu: &Option<eframe::egui_wgpu::RenderState>) -> Option<Screen> {
    match projects::menu(ctx, gpu.is_some())? {
        projects::Open::Editor(e) => Some(Screen::Editor(e)),
        projects::Open::Farm => Some(Screen::Farm(Box::new(farm::FarmGame::default()))),
        projects::Open::World => gpu.as_ref().map(|rs| Screen::World(Box::new(world::app::OpenWorld::new(rs)))),
        projects::Open::Space => gpu.as_ref().map(|rs| Screen::Space(Box::new(space::app::SpaceDemo::new(rs)))),
    }
}
mod editor_tools;

thread_local! {
    static GRAVE: std::cell::RefCell<Vec<Screen>> = const { std::cell::RefCell::new(Vec::new()) };
}
mod story;

fn start_screen() -> Screen {
    match projects::export::bundled_game() {
        Some((scene, title)) => Screen::Editor(Box::new(editor::EditorApp::player(&scene, title))),
        None => Screen::Menu,
    }
}
mod bake;

/// When running from a .app, store projects/settings in a writable home folder
fn app_home() {
    let Ok(exe) = std::env::current_exe() else { return };
    if !exe.to_string_lossy().contains(".app/Contents/MacOS") { return; }
    let home = std::path::PathBuf::from(std::env::var("HOME").unwrap_or_else(|_| "/tmp".into()));
    let dir = if projects::export::bundled_game().is_some() {
        home.join("Library").join("Application Support").join("Ray Engine Games")
    } else {
        home.join("Documents").join("Ray Engine")
    };
    let _ = std::fs::create_dir_all(&dir);
    let _ = std::env::set_current_dir(&dir);
}

/// Where the engine's source files are (inside the app when installed)
pub fn source_root() -> std::path::PathBuf {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(r) = exe.parent().map(|d| d.join("../Resources/source")) {
            if r.join("src").exists() { return r; }
        }
    }
    std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}
mod updater;
