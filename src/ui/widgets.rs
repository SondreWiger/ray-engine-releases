//! Reusable UI pieces so every screen looks consistent.
use super::theme;
use eframe::egui::{self, Color32, CursorIcon, FontId, Pos2, Rect, Rounding, Sense, Stroke, Vec2};

/// Vertical colour gradient filling a rectangle
pub fn gradient(ui: &egui::Ui, rect: Rect, top: Color32, bottom: Color32) {
    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(rect.left_top(), top);
    mesh.colored_vertex(rect.right_top(), top);
    mesh.colored_vertex(rect.right_bottom(), bottom);
    mesh.colored_vertex(rect.left_bottom(), bottom);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    ui.painter().add(egui::Shape::mesh(mesh));
}

/// A large clickable card with a coloured edge, title and subtitle
pub fn card(ui: &mut egui::Ui, title: &str, subtitle: &str, accent: Color32, enabled: bool) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(340.0, 78.0), if enabled { Sense::click() } else { Sense::hover() });
    let v = ui.visuals();
    let hovered = enabled && resp.hovered();
    let r = v.window_rounding.nw;
    let fill = if hovered { v.widgets.hovered.weak_bg_fill } else { v.widgets.inactive.weak_bg_fill };
    let stroke = if hovered { Stroke::new(1.5, accent) } else { v.widgets.noninteractive.bg_stroke };
    let p = ui.painter();
    p.rect(rect, r, fill, stroke);
    p.rect_filled(Rect::from_min_size(rect.min, Vec2::new(6.0, rect.height())),
                  Rounding { nw: r, sw: r, ne: 0.0, se: 0.0 }, accent);
    let text = if enabled { v.text_color() } else { v.weak_text_color() };
    p.text(rect.min + Vec2::new(22.0, 16.0), egui::Align2::LEFT_TOP, title, FontId::proportional(19.0), text);
    p.text(rect.min + Vec2::new(22.0, 44.0), egui::Align2::LEFT_TOP, subtitle, FontId::proportional(13.0), v.weak_text_color());
    if hovered {
        p.text(rect.right_center() - Vec2::new(18.0, 0.0), egui::Align2::RIGHT_CENTER, ">", FontId::proportional(22.0), accent);
    }
    if enabled { resp.on_hover_cursor(CursorIcon::PointingHand) } else { resp }
}

/// Titled group with a subtle background
pub fn section<R>(ui: &mut egui::Ui, title: &str, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    ui.label(egui::RichText::new(title.to_uppercase()).small().strong().color(super::accent()));
    egui::Frame::none()
        .fill(ui.visuals().faint_bg_color)
        .rounding(ui.visuals().window_rounding.nw * 0.75)
        .inner_margin(egui::Margin::same(10.0))
        .show(ui, |ui| { ui.set_width(ui.available_width()); add(ui) })
        .inner
}

/// "Label ........ value" row
pub fn stat(ui: &mut egui::Ui, label: &str, value: impl Into<String>) {
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new(label).weak());
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| { ui.strong(value.into()); });
    });
}

/// Theme preview tile
pub fn swatch(ui: &mut egui::Ui, name: &str, bg: [u8; 3], panel: [u8; 3], text: [u8; 3], accent: [u8; 3], selected: bool) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(124.0, 70.0), Sense::click());
    let p = ui.painter();
    let ring = if selected { Stroke::new(2.0, theme::rgb(accent)) }
               else if resp.hovered() { Stroke::new(1.0, ui.visuals().widgets.hovered.bg_stroke.color) }
               else { Stroke::new(1.0, ui.visuals().widgets.noninteractive.bg_stroke.color) };
    p.rect(rect, 8.0, theme::rgb(bg), ring);
    let inner = Rect::from_min_size(rect.min + Vec2::new(8.0, 8.0), Vec2::new(50.0, 34.0));
    p.rect_filled(inner, 5.0, theme::rgb(panel));
    p.rect_filled(Rect::from_min_size(Pos2::new(inner.right() + 6.0, inner.top()), Vec2::new(26.0, 10.0)), 4.0, theme::rgb(accent));
    p.text(Pos2::new(rect.left() + 10.0, rect.bottom() - 10.0), egui::Align2::LEFT_BOTTOM, name,
           FontId::proportional(12.0), theme::rgb(text));
    resp.on_hover_cursor(CursorIcon::PointingHand)
}
