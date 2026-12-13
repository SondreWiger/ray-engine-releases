// The "How it's made" window: overview, real source code, project notes
use crate::projects::{files, intro, open_folder, Project};
use eframe::egui;
use egui::RichText;
use std::fs;
use std::path::Path;

#[derive(Default)]
pub struct Guide {
    pub open: bool,
    project: Option<Project>,
    tab: u8,
    file: usize,
    loaded: Option<usize>,
    text: String,
    find: String,
    start: usize,
    jump: bool,
    notes: String,
}

impl Guide {
    pub fn set(&mut self, p: &Project) {
        if self.project.as_ref().map(|q| q.dir != p.dir).unwrap_or(true) {
            let open = self.open;
            *self = Guide { open, project: Some(p.clone()), notes: fs::read_to_string(p.notes_path()).unwrap_or_default(), ..Default::default() };
        }
    }
}

fn read_source(rel: &str, p: &Project) -> String {
    if rel == "@scene" {
        return fs::read_to_string(p.scene_path()).unwrap_or_else(|_| "(no scene.json yet - press Save in the editor)".into());
    }
    let path = crate::source_root().join(rel);
    fs::read_to_string(&path).unwrap_or_else(|_| format!("Could not read {}", path.display()))
}

fn outline(text: &str) -> Vec<(usize, String)> {
    let keys = ["pub fn ", "fn ", "pub struct ", "struct ", "pub enum ", "enum ", "impl "];
    text.lines().enumerate().filter_map(|(i, l)| {
        let indent = l.len() - l.trim_start().len();
        let t = l.trim();
        if indent <= 4 && keys.iter().any(|k| t.starts_with(k)) {
            let mut s = t.split('{').next().unwrap_or(t).trim().to_string();
            if s.chars().count() > 44 { s = s.chars().take(42).collect::<String>() + ".."; }
            Some((i, s))
        } else { None }
    }).collect()
}

pub fn window(ctx: &egui::Context, g: &mut Guide) {
    if !g.open { return; }
    let Some(p) = g.project.clone() else { g.open = false; return; };
    let list = files(p.kind);
    let mut open = true;
    egui::Window::new(format!("How it's made: {}", p.name))
        .id(egui::Id::new("project_guide"))
        .default_size([840.0, 580.0])
        .resizable(true)
        .open(&mut open)
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.selectable_value(&mut g.tab, 0, "Overview");
                ui.selectable_value(&mut g.tab, 1, "Source code");
                ui.selectable_value(&mut g.tab, 2, "Notes");
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("Open project folder").clicked() { open_folder(&p.dir); }
                });
            });
            ui.separator();
            match g.tab {
                0 => overview(ui, g, &p, list),
                1 => source(ui, g, &p, list),
                _ => notes(ui, g, &p),
            }
        });
    if !open { g.open = false; }
}

fn overview(ui: &mut egui::Ui, g: &mut Guide, p: &Project, list: &[(&str, &str)]) {
    egui::ScrollArea::vertical().auto_shrink([false; 2]).show(ui, |ui| {
        for (i, line) in crate::projects::intro_for(p).lines().enumerate() {
            if i == 0 { ui.heading(line); } else if line.is_empty() { ui.add_space(6.0); } else { ui.label(line); }
        }
        ui.add_space(12.0);
        ui.label(RichText::new("Files").strong().size(16.0));
        for (i, (f, d)) in list.iter().enumerate() {
            ui.horizontal(|ui| {
                if ui.button("View").clicked() { g.tab = 1; g.file = i; }
                let name = if *f == "@scene" { "scene.json (this project)" } else { *f };
                ui.label(RichText::new(name).monospace().strong());
            });
            ui.label(RichText::new(*d).weak());
            ui.add_space(4.0);
        }
    });
}

fn source(ui: &mut egui::Ui, g: &mut Guide, p: &Project, list: &[(&str, &str)]) {
    if g.file >= list.len() { g.file = 0; }
    if g.loaded != Some(g.file) {
        g.text = read_source(list[g.file].0, p);
        g.loaded = Some(g.file);
        g.start = 0;
        g.find.clear();
        g.jump = true;
    }
    egui::SidePanel::left("guide_files").resizable(true).default_width(240.0).show_inside(ui, |ui| {
        egui::ScrollArea::vertical().auto_shrink([false; 2]).show(ui, |ui| {
            for (i, (f, _)) in list.iter().enumerate() {
                let name = if *f == "@scene" { "scene.json" } else { *f };
                if ui.selectable_label(g.file == i, RichText::new(name).monospace()).clicked() { g.file = i; }
            }
            ui.separator();
            ui.label(RichText::new("Outline (click to jump)").strong());
            for (ln, label) in outline(&g.text) {
                if ui.small_button(label).clicked() { g.start = ln; g.find.clear(); g.jump = true; }
            }
        });
    });
    egui::CentralPanel::default().show_inside(ui, |ui| {
        ui.label(RichText::new(list[g.file].1).weak());
        ui.horizontal(|ui| {
            ui.label("Find:");
            ui.text_edit_singleline(&mut g.find);
            if g.start > 0 && ui.button("Back to top").clicked() { g.start = 0; g.jump = true; }
        });
        let q = g.find.to_lowercase();
        let skip = if q.is_empty() { g.start } else { 0 };
        let mut shown = String::new();
        for (i, l) in g.text.lines().enumerate().skip(skip) {
            if q.is_empty() || l.to_lowercase().contains(&q) { shown.push_str(&format!("{:>5}  {}\n", i + 1, l)); }
        }
        if shown.is_empty() { shown = "(no matches)".into(); }
        let mut sa = egui::ScrollArea::vertical().auto_shrink([false; 2]);
        if g.jump { sa = sa.vertical_scroll_offset(0.0); g.jump = false; }
        sa.show(ui, |ui| {
            ui.add(egui::TextEdit::multiline(&mut shown.as_str()).code_editor().desired_width(f32::INFINITY));
        });
    });
}

fn notes(ui: &mut egui::Ui, g: &mut Guide, p: &Project) {
    ui.label("Your notes for this project (saved as notes.md in the project folder).");
    let h = (ui.available_height() - 40.0).max(100.0);
    egui::ScrollArea::vertical().max_height(h).show(ui, |ui| {
        ui.add(egui::TextEdit::multiline(&mut g.notes).desired_width(f32::INFINITY).desired_rows(20));
    });
    if ui.button("Save notes").clicked() { let _ = fs::write(p.notes_path(), &g.notes); }
}
