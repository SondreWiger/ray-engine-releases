//! The map: a top-down view onto a plane through Earth, with pan, zoom and tools to
//! draw routes for the autopilot and to place the ship anywhere.
use super::orbit::{DVec3, Elements, Route, System};
use eframe::egui::{self, Color32, Pos2, Stroke};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tool {
    /// Drag to pan (right-drag and middle-drag always pan)
    Pan,
    /// Drag to draw a route; it replaces the old one when you let go
    Draw,
    /// Click to put the ship on a circular orbit through that point
    Place,
}

pub struct MapView {
    /// Map plane: e1 to the right, e2 up, normal out of the screen
    pub e1: DVec3,
    pub e2: DVec3,
    /// World point (relative to Earth) at the centre of the view
    pub center: DVec3,
    /// Metres per screen point
    pub scale: f64,
    pub tool: Tool,
    pub follow: bool,
    drawing: Vec<DVec3>,
    pub status: String,
}

impl Default for MapView {
    fn default() -> Self {
        Self { e1: DVec3::X, e2: DVec3::Z * -1.0, center: DVec3::ZERO, scale: 40_000.0, tool: Tool::Draw,
               follow: false, drawing: Vec::new(), status: String::new() }
    }
}

/// What the map wants the app to do after this frame
pub enum MapAction { None, NewRoute(Vec<DVec3>), Place(DVec3) }

impl MapView {
    /// Look straight down on the ship's current orbit
    pub fn align_to_orbit(&mut self, sys: &System, ship: usize) {
        let Some((r, v, _)) = sys.relative(ship) else { return };
        let n = r.cross(v).normalize();
        if n.length() < 0.5 { return; }
        let e1 = r.normalize();
        self.e1 = e1;
        self.e2 = n.cross(e1);
    }

    /// Look down from above the north pole
    pub fn align_to_equator(&mut self) { self.e1 = DVec3::X; self.e2 = DVec3::Z * -1.0; }

    pub fn normal(&self) -> DVec3 { self.e1.cross(self.e2) }

    fn to_screen(&self, rect: egui::Rect, q: DVec3) -> Pos2 {
        let d = q - self.center;
        rect.center() + egui::vec2((d.dot(self.e1) / self.scale) as f32, -(d.dot(self.e2) / self.scale) as f32)
    }

    fn to_world(&self, rect: egui::Rect, p: Pos2) -> DVec3 {
        let d = p - rect.center();
        // stay in the map plane: drop the centre's out-of-plane part
        let c = self.center - self.normal() * self.center.dot(self.normal());
        c + self.e1 * (d.x as f64 * self.scale) - self.e2 * (d.y as f64 * self.scale)
    }

    pub fn show(&mut self, ui: &mut egui::Ui, sys: &System, ship: usize, path: &[DVec3]) -> MapAction {
        let rect = ui.available_rect_before_wrap();
        let resp = ui.allocate_rect(rect, egui::Sense::click_and_drag());
        let p = ui.painter_at(rect);
        p.rect_filled(rect, 0.0, Color32::from_rgb(6, 8, 14));
        let Some((r, v, parent)) = sys.relative(ship) else { return MapAction::None };
        if self.follow { self.center = r; }

        // ---- input ----
        let mut action = MapAction::None;
        if let Some(hover) = resp.hover_pos() {
            let zoom = ui.input(|i| i.smooth_scroll_delta.y + (i.zoom_delta() - 1.0) * 200.0);
            if zoom != 0.0 {
                let before = self.to_world(rect, hover);
                self.scale = (self.scale * (1.0 - zoom as f64 * 0.002).clamp(0.5, 2.0)).clamp(50.0, 5.0e6);
                let after = self.to_world(rect, hover);
                self.center = self.center + (before - after);
                self.follow = false;
            }
        }
        let pan_button = ui.input(|i| i.pointer.secondary_down() || i.pointer.middle_down());
        if resp.dragged() && (pan_button || self.tool == Tool::Pan) {
            let d = resp.drag_delta();
            self.center = self.center - self.e1 * (d.x as f64 * self.scale) + self.e2 * (d.y as f64 * self.scale);
            self.follow = false;
        } else if self.tool == Tool::Draw {
            if let Some(pos) = resp.interact_pointer_pos().filter(|_| resp.dragged() || resp.drag_started()) {
                let w = self.to_world(rect, pos);
                let far_enough = self.drawing.last().map(|l| (*l - w).length() / self.scale > 6.0).unwrap_or(true);
                if far_enough { self.drawing.push(w); }
            }
            if resp.drag_stopped() {
                let pts = std::mem::take(&mut self.drawing);
                let low = pts.iter().any(|q| q.length() < parent.radius);
                if pts.len() >= 2 && !low { action = MapAction::NewRoute(pts); }
                else if low { self.status = "That route goes through the planet. Draw it outside the blue disc.".into(); }
            }
        } else if self.tool == Tool::Place && resp.clicked() {
            if let Some(pos) = resp.interact_pointer_pos() {
                let w = self.to_world(rect, pos);
                if w.length() > parent.radius + 50_000.0 { action = MapAction::Place(w); }
                else { self.status = "Too low: click outside the atmosphere ring.".into(); }
            }
        }

        // ---- drawing ----
        let px = |m: f64| (m / self.scale) as f32;
        let earth_c = self.to_screen(rect, DVec3::ZERO);
        // altitude rings every 1000 km (or 10 000 km when zoomed out)
        let step = if self.scale > 60_000.0 { 10_000_000.0 } else { 1_000_000.0 };
        for k in 1..=12 {
            let rr = parent.radius + step * k as f64;
            p.circle_stroke(earth_c, px(rr), Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(120, 140, 180, 22)));
        }
        p.circle_filled(earth_c, px(parent.radius + 100_000.0), Color32::from_rgb(40, 80, 140));
        p.circle_filled(earth_c, px(parent.radius), Color32::from_rgb(25, 70, 150));
        p.text(earth_c, egui::Align2::CENTER_CENTER, &parent.name, egui::FontId::proportional(12.0), Color32::from_gray(200));

        // other massive bodies (the Moon) and their orbits
        for (j, b) in sys.bodies.iter().enumerate() {
            if b.mu == 0.0 || Some(j) == sys.bodies[ship].parent { continue; }
            let rel = b.pos - sys.bodies[0].pos;
            let c = self.to_screen(rect, rel);
            let o = self.to_screen(rect, DVec3::ZERO);
            p.circle_stroke(o, px(rel.length()), Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(200, 200, 200, 30)));
            p.circle_filled(c, px(b.radius).max(3.0), Color32::from_gray(160));
            p.text(c + egui::vec2(6.0, -6.0), egui::Align2::LEFT_BOTTOM, &b.name, egui::FontId::proportional(12.0), Color32::from_gray(170));
        }

        // predicted path (engines off)
        let pts: Vec<Pos2> = path.iter().map(|q| self.to_screen(rect, *q)).collect();
        if pts.len() > 1 { p.add(egui::Shape::line(pts, Stroke::new(1.6_f32, Color32::from_rgb(110, 220, 150)))); }

        // the route
        if let Some(route) = &sys.bodies[ship].route {
            draw_route(&p, route, |q| self.to_screen(rect, q));
        }
        if self.drawing.len() > 1 {
            let pts: Vec<Pos2> = self.drawing.iter().map(|q| self.to_screen(rect, *q)).collect();
            p.add(egui::Shape::line(pts, Stroke::new(2.0_f32, Color32::from_rgb(255, 210, 120))));
        }

        // apsides
        let el = Elements::from_state(r, v, parent.mu);
        if el.e > 1e-4 && el.e < 1.0 {
            let ev = (v.cross(r.cross(v)) / parent.mu - r / r.length()).normalize();
            for (q, name) in [(ev * el.periapsis, "Pe"), (ev * -el.apoapsis, "Ap")] {
                let s = self.to_screen(rect, q);
                p.circle_filled(s, 3.5, Color32::from_rgb(120, 200, 255));
                let alt = (q.length() - parent.radius) / 1000.0;
                p.text(s + egui::vec2(6.0, 0.0), egui::Align2::LEFT_CENTER, format!("{name} {alt:.0} km"),
                       egui::FontId::proportional(12.0), Color32::from_rgb(160, 210, 255));
            }
        }

        // ship and velocity arrow
        let s = self.to_screen(rect, r);
        let vd = v.normalize();
        let tip = s + egui::vec2(vd.dot(self.e1) as f32, -vd.dot(self.e2) as f32) * 26.0;
        p.arrow(s, tip - s, Stroke::new(1.5_f32, Color32::WHITE));
        p.circle_filled(s, 4.5, Color32::WHITE);
        let off = r.dot(self.normal());
        if off.abs() > 1000.0 {
            p.text(s + egui::vec2(8.0, 8.0), egui::Align2::LEFT_TOP, format!("{:+.0} km off map plane", off / 1000.0),
                   egui::FontId::proportional(11.0), Color32::from_gray(150));
        }

        // scale bar
        let bar_m = nice(self.scale * 120.0);
        let y = rect.bottom() - 18.0;
        let x0 = rect.left() + 14.0;
        p.line_segment([egui::pos2(x0, y), egui::pos2(x0 + px(bar_m), y)], Stroke::new(2.0_f32, Color32::from_gray(200)));
        p.text(egui::pos2(x0, y - 4.0), egui::Align2::LEFT_BOTTOM, format!("{:.0} km", bar_m / 1000.0),
               egui::FontId::proportional(11.0), Color32::from_gray(200));
        if let Some(h) = resp.hover_pos() {
            let w = self.to_world(rect, h);
            p.text(egui::pos2(rect.right() - 10.0, rect.bottom() - 10.0), egui::Align2::RIGHT_BOTTOM,
                   format!("altitude here {:.0} km", (w.length() - parent.radius) / 1000.0),
                   egui::FontId::proportional(11.0), Color32::from_gray(170));
        }
        if !self.status.is_empty() {
            p.text(rect.center_top() + egui::vec2(0.0, 10.0), egui::Align2::CENTER_TOP, &self.status,
                   egui::FontId::proportional(13.0), Color32::from_rgb(255, 180, 120));
        }
        action
    }
}

fn draw_route(p: &egui::Painter, route: &Route, to: impl Fn(DVec3) -> Pos2) {
    let col = if route.active { Color32::from_rgb(255, 170, 60) } else { Color32::from_rgb(160, 120, 80) };
    let mut pts: Vec<Pos2> = route.points.iter().map(|q| to(*q)).collect();
    if route.looped && !pts.is_empty() { pts.push(pts[0]); }
    p.add(egui::Shape::line(pts, Stroke::new(2.0_f32, col)));
    if let Some(first) = route.points.first() { p.circle_filled(to(*first), 4.0, col); }
    if route.active {
        if let Some(t) = route.points.get(route.next) { p.circle_stroke(to(*t), 6.0, Stroke::new(1.5_f32, col)); }
    }
}

/// Round a length down to 1, 2 or 5 times a power of ten
fn nice(m: f64) -> f64 {
    let e = 10f64.powf(m.log10().floor());
    let f = m / e;
    e * if f >= 5.0 { 5.0 } else if f >= 2.0 { 2.0 } else { 1.0 }
}
