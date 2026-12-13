//! The Appearance window (Cmd + , anywhere).
use super::theme::{self, FontChoice, UiSettings, PRESETS};
use super::widgets;
use eframe::egui;

const TABS: [&str; 4] = ["Theme", "Colours", "Layout", "Text"];

pub fn show(ctx: &egui::Context) {
    let (mut s, mut open, mut tab) = { let g = super::lock(); (g.s.clone(), g.open, g.tab) };
    if !open { return; }
    let before = s.clone();

    egui::Window::new("Appearance").open(&mut open).default_width(440.0).resizable(false).collapsible(false)
        .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0]).show(ctx, |ui| {
            ui.horizontal(|ui| {
                for (i, t) in TABS.iter().enumerate() { ui.selectable_value(&mut tab, i, *t); }
            });
            ui.separator();
            match tab {
                0 => widgets::section(ui, "Presets", |ui| {
                    egui::Grid::new("presets").spacing([10.0, 10.0]).show(ui, |ui| {
                        for (i, p) in PRESETS.iter().enumerate() {
                            if widgets::swatch(ui, p.0, p.2, p.3, p.4, p.5, s.preset == p.0).clicked() { s.set_preset(p.0); }
                            if i % 3 == 2 { ui.end_row(); }
                        }
                    });
                }),
                1 => widgets::section(ui, "Colours", |ui| {
                    ui.checkbox(&mut s.dark, "dark mode");
                    egui::Grid::new("colours").num_columns(2).spacing([16.0, 8.0]).show(ui, |ui| {
                        for (label, c) in [("Accent", &mut s.accent), ("Background", &mut s.bg),
                                           ("Panels", &mut s.panel), ("Text", &mut s.text)] {
                            ui.label(label);
                            ui.color_edit_button_srgb(c);
                            ui.end_row();
                        }
                    });
                    ui.add(egui::Slider::new(&mut s.window_alpha, 0.6..=1.0).text("window opacity"));
                    ui.checkbox(&mut s.shadows, "window shadows");
                }),
                2 => widgets::section(ui, "Layout", |ui| {
                    ui.add(egui::Slider::new(&mut s.scale, 0.7..=1.6).text("UI scale"));
                    ui.add(egui::Slider::new(&mut s.rounding, 0.0..=16.0).text("corner rounding"));
                    ui.add(egui::Slider::new(&mut s.spacing, 0.6..=1.6).text("spacing"));
                    ui.separator();
                    ui.label("Editor panels");
                    ui.checkbox(&mut s.layout.show_scene, "show scene panel");
                    ui.checkbox(&mut s.layout.show_inspector, "show inspector");
                    ui.checkbox(&mut s.layout.swap_sides, "swap panel sides");
                }),
                _ => widgets::section(ui, "Text", |ui| {
                    egui::ComboBox::from_label("font").selected_text(s.font.name()).show_ui(ui, |ui| {
                        for f in FontChoice::ALL { ui.selectable_value(&mut s.font, f, f.name()); }
                    });
                    ui.add(egui::Slider::new(&mut s.text_size, 10.0..=20.0).text("text size"));
                    ui.checkbox(&mut s.mono_menlo, "use Menlo for code");
                    ui.separator();
                    ui.heading("Preview heading");
                    ui.label("The quick brown fox jumps over the lazy dog.");
                    ui.code("fn on_update(dt) { move_by(\"Crate\", 1.0 * dt, 0.0, 0.0); }");
                }),
            }
            ui.separator();
            ui.horizontal(|ui| {
                if ui.button("Reset to default").clicked() { s = UiSettings::default(); }
                ui.label(egui::RichText::new("Changes save automatically").small().weak());
            });
        });

    if s != before { theme::save(&s); }
    let mut g = super::lock();
    g.s = s;
    g.open = open;
    g.tab = tab;
}
