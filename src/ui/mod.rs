//! App-wide UI: theme state, the Appearance window, and shared layout helpers.
pub mod settings_window;
pub mod theme;
pub mod widgets;

use eframe::egui;
use std::sync::{Mutex, MutexGuard, OnceLock};
use theme::UiSettings;

pub struct UiState { pub s: UiSettings, applied: Option<UiSettings>, pub open: bool, pub tab: usize }

static STATE: OnceLock<Mutex<UiState>> = OnceLock::new();

pub fn lock() -> MutexGuard<'static, UiState> {
    STATE.get_or_init(|| Mutex::new(UiState { s: theme::load(), applied: None, open: false, tab: 0 }))
        .lock().unwrap_or_else(|e| e.into_inner())
}

pub fn layout() -> theme::Layout { lock().s.layout }
pub fn accent() -> egui::Color32 { theme::rgb(lock().s.accent) }
pub fn toggle_settings() { let mut g = lock(); g.open = !g.open; }

/// Call at the start of every frame: applies theme changes
pub fn apply(ctx: &egui::Context) {
    let mut g = lock();
    if g.applied.as_ref() == Some(&g.s) { return; }
    let fonts_changed = g.applied.as_ref().map(|a| a.font != g.s.font || a.mono_menlo != g.s.mono_menlo).unwrap_or(true);
    if fonts_changed { theme::apply_fonts(ctx, g.s.font, g.s.mono_menlo); }
    ctx.set_style(theme::build_style(&g.s));
    ctx.set_zoom_factor(g.s.scale);
    g.applied = Some(g.s.clone());
}

/// Call at the end of every frame: shortcut, corner button, Appearance window
pub fn overlay(ctx: &egui::Context) {
    if ctx.input(|i| i.modifiers.command && i.key_pressed(egui::Key::Comma)) { toggle_settings(); }
    egui::Area::new(egui::Id::new("ui_settings_btn"))
        .anchor(egui::Align2::LEFT_BOTTOM, [10.0, -10.0])
        .show(ctx, |ui| {
            let b = egui::Button::new(egui::RichText::new("Aa").strong()).rounding(14.0).min_size(egui::vec2(32.0, 28.0));
            if ui.add(b).on_hover_text("Appearance (Cmd + ,)").clicked() { toggle_settings(); }
        });
    settings_window::show(ctx);
}

/// A themed side panel whose side can be swapped in settings
pub fn side(id: &str, default_right: bool) -> egui::SidePanel {
    let (right, s) = { let g = lock(); (default_right ^ g.s.layout.swap_sides, g.s.clone()) };
    let frame = egui::Frame::none()
        .fill(theme::rgb(s.panel))
        .inner_margin(egui::Margin::same(10.0 * s.spacing))
        .stroke(egui::Stroke::new(1.0, theme::shade(s.panel, if s.dark { 14 } else { -14 })));
    let p = if right { egui::SidePanel::right(egui::Id::new(id)) } else { egui::SidePanel::left(egui::Id::new(id)) };
    p.resizable(true).frame(frame)
}
