// Main menu with project management
use super::*;
use eframe::egui;
use egui::{Color32, RichText};
use std::sync::{Mutex, MutexGuard, OnceLock};

mod guide;
use guide::Guide;

pub enum Open { Editor(Box<crate::editor::EditorApp>), Farm, World, Space }

struct MenuState {
    projects: Vec<Project>,
    loaded: bool,
    new_name: String,
    new_kind: Kind,
    from_demo: bool,
    search: String,
    confirm_delete: Option<PathBuf>,
    rename: Option<(PathBuf, String)>,
    status: String, new_group: String, collapsed: Vec<String>, move_text: String,
}

impl Default for MenuState {
    fn default() -> Self {
        Self { projects: vec![], loaded: false, new_name: String::new(), new_kind: Kind::Scene, from_demo: false,
            search: String::new(), confirm_delete: None, rename: None, status: String::new(), new_group: String::new(), collapsed: vec![], move_text: String::new() }
    }
}

#[derive(Default)]
struct State { menu: MenuState, guide: Guide, current: Option<Project>, in_game: bool, export: super::export::ExportUi }

static STATE: OnceLock<Mutex<State>> = OnceLock::new();
fn st() -> MutexGuard<'static, State> {
    STATE.get_or_init(|| Mutex::new(State::default())).lock().unwrap_or_else(|e| e.into_inner())
}

enum Action { Open(Project), Guide(Project), Duplicate(Project), Delete(Project), Rename(Project, String), SetGroup(Project, String), Export(Project), Create }

fn ago(t: u64) -> String {
    if t == 0 { return "never".into(); }
    let d = now().saturating_sub(t);
    if d < 60 { "just now".into() } else if d < 3600 { format!("{} min ago", d / 60) }
    else if d < 86400 { format!("{} h ago", d / 3600) } else { format!("{} days ago", d / 86400) }
}

fn badge(ui: &mut egui::Ui, k: Kind) {
    let (t, c) = match k {
        Kind::Scene => ("3D", Color32::from_rgb(110, 170, 255)),
        Kind::Farm => ("FARM", Color32::from_rgb(140, 210, 120)),
        Kind::World => ("WORLD", Color32::from_rgb(240, 190, 100)),
        Kind::Space => ("SPACE", Color32::from_rgb(170, 140, 255)),
    };
    ui.label(RichText::new(format!(" {t} ")).small().strong().color(Color32::from_rgb(20, 20, 24)).background_color(c));
}

fn card(ui: &mut egui::Ui, p: &Project, m: &mut MenuState, action: &mut Option<Action>) {
    egui::Frame::group(ui.style()).rounding(10.0).inner_margin(12.0).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| { badge(ui, p.kind); ui.label(RichText::new(&p.name).size(17.0).strong()); git_badge(ui, p); });
        let sub = if p.demo { format!("{} - demo project", p.kind.name()) } else { format!("{} - edited {}", p.kind.name(), ago(p.modified)) };
        ui.label(RichText::new(sub).small().weak());
        if !p.description.is_empty() { ui.label(&p.description); }
        ui.add_space(4.0);
        let renaming = matches!(&m.rename, Some((d, _)) if *d == p.dir);
        if renaming {
            ui.horizontal(|ui| {
                let mut done = false;
                if let Some((_, t)) = &mut m.rename {
                    ui.text_edit_singleline(t);
                    if ui.button("Save").clicked() { *action = Some(Action::Rename(p.clone(), t.clone())); done = true; }
                }
                if ui.button("Cancel").clicked() { done = true; }
                if done { m.rename = None; }
            });
        } else if m.confirm_delete.as_ref() == Some(&p.dir) {
            ui.horizontal(|ui| {
                ui.colored_label(Color32::from_rgb(240, 120, 110), "Delete this project?");
                if ui.button("Yes, move to trash").clicked() { *action = Some(Action::Delete(p.clone())); m.confirm_delete = None; }
                if ui.button("Cancel").clicked() { m.confirm_delete = None; }
            });
        } else {
            ui.horizontal_wrapped(|ui| {
                if ui.button(RichText::new("Open").strong()).clicked() { *action = Some(Action::Open(p.clone())); }
                if ui.button("How it's made").clicked() { *action = Some(Action::Guide(p.clone())); }
                if ui.button(if p.demo { "Copy to my projects" } else { "Duplicate" }).clicked() { *action = Some(Action::Duplicate(p.clone())); }
                if ui.button("Folder").clicked() { open_folder(&p.dir); } if !p.demo { group_menu(ui, p, m, action); } if p.kind == Kind::Scene && ui.button("Export").clicked() { *action = Some(Action::Export(p.clone())); }
                if !p.demo {
                    if ui.button("Rename").clicked() { m.rename = Some((p.dir.clone(), p.name.clone())); }
                    if ui.button("Delete").clicked() { m.confirm_delete = Some(p.dir.clone()); }
                }
            });
        }
    });
    ui.add_space(8.0);
}

pub fn menu(ctx: &egui::Context, has_gpu: bool) -> Option<Open> {
    let mut guard = st();
    let s = &mut *guard;
    s.in_game = false;
    if !s.menu.loaded { ensure_demos(); s.menu.projects = list(); s.menu.loaded = true; }
    let mut action: Option<Action> = None;
    let m = &mut s.menu;

    egui::TopBottomPanel::bottom("menu_bottom").show(ctx, |ui| {
        ui.horizontal(|ui| {
            if ui.button("Appearance").clicked() { crate::ui::toggle_settings(); }
            if ui.button("Refresh").clicked() { m.projects = list(); } if ui.button("Check for updates").clicked() { crate::updater::check_now(true); }
            if ui.button("Projects folder").clicked() { let _ = fs::create_dir_all(ROOT); open_folder(Path::new(ROOT)); }
            ui.label(RichText::new(&m.status).weak());
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| { ui.label(RichText::new(format!("v{}", crate::updater::VERSION)).weak()); });
        });
    });

    egui::CentralPanel::default().show(ctx, |ui| {
        ui.add_space(12.0);
        ui.vertical_centered(|ui| {
            ui.label(RichText::new("RAY ENGINE").size(40.0).strong());
            ui.label(RichText::new("Open a project, start a new one, or open a demo to see how it is made").weak());
        });
        ui.add_space(12.0);
        let all = m.projects.clone();
        ui.columns(2, |cols| {
            let ui = &mut cols[0];
            ui.horizontal(|ui| {
                ui.label(RichText::new("Your projects").size(20.0).strong());
                ui.add(egui::TextEdit::singleline(&mut m.search).hint_text("Search").desired_width(160.0));
            });
            ui.add_space(6.0);
            let q = m.search.to_lowercase();
            let mine: Vec<&Project> = all.iter().filter(|p| !p.demo && (p.name.to_lowercase().contains(&q) || p.group.to_lowercase().contains(&q))).collect();
            ui.push_id("mine", |ui| {
                egui::ScrollArea::vertical().auto_shrink([false; 2]).show(ui, |ui| {
                    if mine.is_empty() { ui.label(RichText::new("No projects yet. Create one on the right, or copy a demo.").weak()); }
                    grouped(ui, &mine, m, &mut action);
                });
            });

            let ui = &mut cols[1];
            ui.label(RichText::new("New project").size(20.0).strong());
            egui::Frame::group(ui.style()).rounding(10.0).inner_margin(12.0).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| { ui.label("Name"); ui.add(egui::TextEdit::singleline(&mut m.new_name).hint_text("My game")); }); group_field(ui, m);
                ui.horizontal(|ui| { for k in Kind::ALL { ui.selectable_value(&mut m.new_kind, k, k.name()); } });
                if m.new_kind == Kind::Scene {
                    ui.checkbox(&mut m.from_demo, "Start from the showcase scene instead of an empty floor");
                } else {
                    ui.label(RichText::new("Runs the built-in game from src/. The project holds your notes, and is where its settings will go.").small().weak());
                }
                if ui.button(RichText::new("Create project").strong()).clicked() { action = Some(Action::Create); }
            });
            ui.add_space(10.0);
            ui.label(RichText::new("Demo projects").size(20.0).strong());
            ui.push_id("demos", |ui| {
                egui::ScrollArea::vertical().auto_shrink([false; 2]).show(ui, |ui| {
                    for p in all.iter().filter(|p| p.demo) { card(ui, p, m, &mut action); }
                });
            });
        });
    });

    match action {
        None => None,
        Some(Action::Create) => {
            let name = if m.new_name.trim().is_empty() { "My game".to_string() } else { m.new_name.clone() };
            let mut p = create(&name, m.new_kind, m.from_demo); p.group = m.new_group.trim().to_string(); p.save(); super::farm_scene::convert_old_farms();
            m.status = format!("Created {}", p.name);
            m.new_name.clear();
            m.projects = list();
            None
        }
        Some(Action::Duplicate(p)) => {
            m.status = match duplicate(&p) { Some(n) => format!("Copied to {}", n.name), None => "Copy failed".into() };
            m.projects = list();
            None
        }
        Some(Action::Delete(p)) => { delete(&p); m.status = format!("Moved {} to projects/.trash", p.name); m.projects = list(); None }
        Some(Action::Rename(mut p, n)) => { p.name = n; p.touch(); m.projects = list(); None }
        Some(Action::Export(p)) => { s.export.open_for(&p); None } Some(Action::SetGroup(mut p, g)) => { p.group = g; p.save(); m.projects = list(); None } Some(Action::Guide(p)) => { s.guide.set(&p); s.guide.open = true; None }
        Some(Action::Open(mut p)) => {
            if matches!(p.kind, Kind::World | Kind::Space) && !has_gpu { m.status = "The open world needs the GPU renderer, which isn't available.".into(); return None; }
            p.touch();
            m.projects = list();
            s.guide.set(&p);
            s.current = Some(p.clone());
            s.in_game = true;
            Some(match p.kind {
                Kind::Scene => Open::Editor(Box::new(crate::editor::EditorApp::open_project(&p.scene_path()))),
                Kind::Farm => Open::Farm,
                Kind::World => Open::World,
                Kind::Space => Open::Space,
            })
        }
    }
}

pub fn overlay(ctx: &egui::Context) {
    let mut guard = st();
    let s = &mut *guard;
    if s.in_game {
        if let Some(p) = s.current.clone() {
            egui::Area::new(egui::Id::new("guide_button"))
                .anchor(egui::Align2::RIGHT_BOTTOM, [-14.0, -54.0])
                .show(ctx, |ui| {
                    if ui.button(format!("How it's made: {}", p.name)).clicked() { s.guide.set(&p); s.guide.open = !s.guide.open; }
                });
        }
    }
    guide::window(ctx, &mut s.guide); super::export::window(ctx, &mut s.export);
}

// ---------- Groups ----------

fn groups_of(ps: &[Project]) -> Vec<String> {
    let mut g: Vec<String> = ps.iter().filter(|p| !p.demo && !p.group.is_empty()).map(|p| p.group.clone()).collect();
    g.sort();
    g.dedup();
    g
}

fn group_field(ui: &mut egui::Ui, m: &mut MenuState) {
    ui.horizontal(|ui| {
        ui.label("Group");
        ui.add(egui::TextEdit::singleline(&mut m.new_group).hint_text("optional").desired_width(140.0));
        let gs = groups_of(&m.projects);
        if !gs.is_empty() {
            ui.menu_button("pick", |ui| {
                for g in gs {
                    if ui.button(&g).clicked() { m.new_group = g.clone(); ui.close_menu(); }
                }
            });
        }
    });
}

fn group_menu(ui: &mut egui::Ui, p: &Project, m: &mut MenuState, action: &mut Option<Action>) {
    ui.menu_button("Group", |ui| {
        for g in groups_of(&m.projects) {
            if ui.selectable_label(p.group == g, &g).clicked() {
                *action = Some(Action::SetGroup(p.clone(), g));
                ui.close_menu();
            }
        }
        if !p.group.is_empty() && ui.button("No group").clicked() {
            *action = Some(Action::SetGroup(p.clone(), String::new()));
            ui.close_menu();
        }
        ui.separator();
        ui.horizontal(|ui| {
            ui.add(egui::TextEdit::singleline(&mut m.move_text).hint_text("New group").desired_width(120.0));
            if ui.button("Add").clicked() && !m.move_text.trim().is_empty() {
                *action = Some(Action::SetGroup(p.clone(), m.move_text.trim().to_string()));
                m.move_text.clear();
                ui.close_menu();
            }
        });
    });
}

fn grouped(ui: &mut egui::Ui, mine: &[&Project], m: &mut MenuState, action: &mut Option<Action>) {
    let groups = groups_of(&m.projects);
    for g in &groups {
        let items: Vec<&Project> = mine.iter().copied().filter(|p| p.group == *g).collect();
        if items.is_empty() { continue; }
        let open = !m.collapsed.contains(g);
        let head = format!("{}  {}   ({})", if open { "v" } else { ">" }, g, items.len());
        let resp = ui.add(egui::Label::new(RichText::new(head).strong().size(15.0)).sense(egui::Sense::click()));
        if resp.clicked() {
            if open { m.collapsed.push(g.clone()); } else { m.collapsed.retain(|x| x != g); }
        }
        if open {
            ui.indent(("group", g.as_str()), |ui| {
                for p in items { card(ui, p, m, action); }
            });
        }
        ui.add_space(4.0);
    }
    let ungrouped: Vec<&Project> = mine.iter().copied().filter(|p| p.group.is_empty()).collect();
    if !ungrouped.is_empty() {
        if !groups.is_empty() { ui.label(RichText::new("Ungrouped").strong().size(15.0)); }
        for p in ungrouped { card(ui, p, m, action); }
    }
}

// ---------- Git badges ----------

static GIT_CACHE: Mutex<Option<(std::time::Instant, Vec<(PathBuf, Option<(String, String)>)>)>> = Mutex::new(None);

/// (branch, host) when the project folder is a Git repo
fn git_info(dir: &Path) -> Option<(String, String)> {
    let mut guard = GIT_CACHE.lock().unwrap_or_else(|e| e.into_inner());
    let fresh = guard.as_ref().map(|(t, _)| t.elapsed().as_secs() < 5).unwrap_or(false);
    if !fresh { *guard = Some((std::time::Instant::now(), Vec::new())); }
    let cache = &mut guard.as_mut().unwrap().1;
    if let Some((_, v)) = cache.iter().find(|(d, _)| d == dir) { return v.clone(); }
    let head = fs::read_to_string(dir.join(".git").join("HEAD")).ok();
    let info = head.map(|h| {
        let branch = h.trim().strip_prefix("ref: refs/heads/").unwrap_or("detached").to_string();
        let cfg = fs::read_to_string(dir.join(".git").join("config")).unwrap_or_default();
        let host = if cfg.contains("github.com") { "GitHub" }
            else if cfg.contains("gitlab") { "GitLab" }
            else if cfg.contains("[remote") { "remote" } else { "local" };
        (branch, host.to_string())
    });
    cache.push((dir.to_path_buf(), info.clone()));
    info
}

fn git_badge(ui: &mut egui::Ui, p: &Project) {
    match git_info(&p.dir) {
        Some((branch, host)) => {
            let t = RichText::new(format!(" GIT {branch} · {host} ")).small().strong()
                .color(Color32::from_rgb(15, 30, 15)).background_color(Color32::from_rgb(120, 210, 120));
            ui.label(t).on_hover_text("This project folder is a Git repository");
        }
        None if !p.demo => {
            ui.label(RichText::new(" no git ").small().color(Color32::from_gray(160)).background_color(Color32::from_gray(50)));
            if ui.small_button("Make Git repo").on_hover_text("Runs git init in the project folder").clicked() {
                let _ = std::process::Command::new("git").arg("init").current_dir(&p.dir).output();
                *GIT_CACHE.lock().unwrap_or_else(|e| e.into_inner()) = None;
            }
        }
        None => {}
    }
}
