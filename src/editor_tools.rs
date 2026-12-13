// Editor camera (fly / pan / orbit / zoom / focus) and move + scale gizmos
use crate::camera::Camera;
use crate::math::Vec3;
use crate::scene::{Scene, Shape};
use eframe::egui::{self, Color32, Pos2, Stroke};

pub struct CamState {
    pub speed: f32,
    pub pivot_dist: f32,
    pub hovered: bool, pub trackpad: bool,
}

impl Default for CamState {
    fn default() -> Self {
        Self { speed: 6.0, pivot_dist: 8.0, hovered: false, trackpad: cfg!(target_os = "macos") }
    }
}

#[derive(Clone, Copy, PartialEq, Default)]
pub enum Mode {
    #[default]
    Move,
    Scale, Rotate,
}

#[derive(Default)]
pub struct Gizmo {
    pub mode: Mode,
    pub snap: bool,
    active: Option<usize>,
    start: Vec3,
    start_r: f32,
    accum: f32,
}

fn get(v: Vec3, k: usize) -> f32 {
    match k { 0 => v.x, 1 => v.y, _ => v.z }
}

fn set(v: &mut Vec3, k: usize, x: f32) {
    match k { 0 => v.x = x, 1 => v.y = x, _ => v.z = x }
}

fn seg_dist(p: Pos2, a: Pos2, b: Pos2) -> f32 {
    let ab = b - a;
    let t = ((p - a).dot(ab) / ab.length_sq().max(1e-6)).clamp(0.0, 1.0);
    (a + ab * t - p).length()
}

/// Fly while the right mouse button is held over the viewport
pub fn fly(ctx: &egui::Context, cam: &mut Camera, st: &mut CamState, dt: f32) {
    let (rmb, scroll, fast) = ctx.input(|i| {
        ((i.pointer.secondary_down() || i.modifiers.ctrl), i.smooth_scroll_delta.y, i.modifiers.shift)
    });
    if !rmb || !st.hovered {
        return;
    }
    let down = |k: egui::Key| ctx.input(|i| i.key_down(k));
    if scroll != 0.0 {
        st.speed = (st.speed * (1.0 + scroll * 0.003)).clamp(0.5, 200.0);
    }
    let (f, r, _) = cam.basis();
    let mut mv = Vec3::default();
    if down(egui::Key::W) { mv = mv + f; }
    if down(egui::Key::S) { mv = mv - f; }
    if down(egui::Key::D) { mv = mv + r; }
    if down(egui::Key::A) { mv = mv - r; }
    if down(egui::Key::E) { mv.y += 1.0; }
    if down(egui::Key::Q) { mv.y -= 1.0; }
    let sp = st.speed * if fast { 3.0 } else { 1.0 } * dt;
    cam.position = cam.position + mv * sp;
}

/// Returns true when the gizmo uses the mouse (so the click should not select)
pub fn viewport(
    ui: &egui::Ui,
    resp: &egui::Response,
    cam: &mut Camera,
    st: &mut CamState,
    gz: &mut Gizmo,
    scene: &mut Scene,
    selected: &mut Option<usize>,
) -> bool {
    let rect = resp.rect;
    st.hovered = resp.hovered() || resp.dragged();
    let typing = ui.ctx().wants_keyboard_input();
    let (rmb, primary_down, mods, scroll, press, hover) = ui.input(|i| {
        (
            (i.pointer.secondary_down() || i.modifiers.ctrl),
            i.pointer.primary_down(),
            i.modifiers,
            i.smooth_scroll_delta.y,
            i.pointer.press_origin(),
            i.pointer.hover_pos(),
        )
    });
    let key = |k: egui::Key| !typing && !rmb && ui.input(|i| i.key_pressed(k));

    toolbar(ui, rect, gz, st);

    // Zoom
    if !st.trackpad && st.hovered && !rmb && scroll != 0.0 {
        if cam.is_ortho() {
            cam.ortho_size = (cam.ortho_size * (1.0 - scroll * 0.002)).clamp(0.5, 500.0);
        } else {
            let step = scroll * 0.002 * st.pivot_dist.max(1.0);
            cam.position = cam.position + cam.forward() * step;
            st.pivot_dist = (st.pivot_dist - step).max(0.5);
        }
    }

    // Pan
    if resp.dragged_by(egui::PointerButton::Middle) {
        let d = resp.drag_delta();
        let (_, r, u) = cam.basis();
        let k = if cam.is_ortho() {
            2.0 * cam.ortho_size / rect.height()
        } else {
            2.0 * st.pivot_dist * (cam.fov * 0.5).tan() / rect.height()
        };
        cam.position = cam.position - r * (d.x * k) + u * (d.y * k);
    }

    let sel = (*selected).filter(|&i| i < scene.objects.len()); trackpad(ui, cam, st, None);

    // Orbit
    if mods.alt && resp.dragged_by(egui::PointerButton::Primary) {
        let pivot = match sel {
            Some(_) => cam.position + cam.forward() * st.pivot_dist,
            None => cam.position + cam.forward() * st.pivot_dist,
        };
        let dist = (pivot - cam.position).length().max(0.5);
        let d = resp.drag_delta();
        cam.yaw += d.x * 0.006;
        cam.pitch = (cam.pitch - d.y * 0.006).clamp(-1.5, 1.5);
        cam.position = pivot - cam.forward() * dist;
        st.pivot_dist = dist;
        return true;
    }

    if key(egui::Key::W) { gz.mode = Mode::Move; }
    if key(egui::Key::R) { gz.mode = Mode::Scale; } if key(egui::Key::E) { gz.mode = Mode::Rotate; }

    let Some(i) = sel else {
        gz.active = None;
        return false;
    };

    // Focus
    if key(egui::Key::F) {
        let o = &scene.objects[i];
        let rad = o.shape.bounds().map(|(a, b)| (b - a).length() * 0.5).unwrap_or(2.0);
        let dist = (rad * 2.5).max(2.0);
        cam.look_at(o.shape.position(), dist);
        st.pivot_dist = dist;
        if cam.is_ortho() { cam.ortho_size = rad.max(1.0) * 1.5; }
    }

    // Nudge, delete, duplicate
    let ax = |v: Vec3| {
        if v.x.abs() > v.z.abs() { Vec3::new(v.x.signum(), 0.0, 0.0) }
        else { Vec3::new(0.0, 0.0, v.z.signum()) }
    };
    let (ff, rr) = (cam.flat_forward(), cam.flat_right());
    let mut mv = Vec3::default();
    if key(egui::Key::ArrowUp) { mv = mv + ax(ff); }
    if key(egui::Key::ArrowDown) { mv = mv - ax(ff); }
    if key(egui::Key::ArrowRight) { mv = mv + ax(rr); }
    if key(egui::Key::ArrowLeft) { mv = mv - ax(rr); }
    if key(egui::Key::PageUp) { mv.y += 1.0; }
    if key(egui::Key::PageDown) { mv.y -= 1.0; }
    if mv.length() > 0.0 {
        let p = scene.objects[i].shape.position();
        scene.objects[i].shape.set_position(p + mv * 0.25);
    }
    if key(egui::Key::Delete) || key(egui::Key::Backspace) {
        scene.objects.remove(i);
        *selected = None;
        gz.active = None;
        return false;
    }
    if mods.command && key(egui::Key::D) {
        let mut o = scene.objects[i].clone();
        o.name.push_str(" copy");
        let p = o.shape.position();
        o.shape.set_position(p + Vec3::new(1.0, 0.0, 0.0));
        scene.objects.push(o);
        *selected = Some(scene.objects.len() - 1);
        return false;
    }

    if gz.mode == Mode::Rotate { rotate_gizmo(ui, resp, cam, gz, scene, i, mods, primary_down, press, hover) } else { gizmo(ui, resp, cam, gz, scene, i, mods, primary_down, press, hover) }
}

/// Mac trackpad: two fingers orbit, Shift pans, pinch or Cmd zooms
pub fn trackpad(ui: &egui::Ui, cam: &mut Camera, st: &mut CamState, pivot: Option<Vec3>) {
    if !st.trackpad || !st.hovered {
        return;
    }
    let (scroll, zoom, shift, cmd, ctrl) = ui.input(|i| {
        (i.smooth_scroll_delta, i.zoom_delta(), i.modifiers.shift, i.modifiers.command, i.modifiers.ctrl)
    });
    if ctrl {
        return;
    }
    if zoom != 1.0 {
        if cam.is_ortho() {
            cam.ortho_size = (cam.ortho_size / zoom).clamp(0.5, 500.0);
        } else {
            let step = (zoom - 1.0) * st.pivot_dist * 2.0;
            cam.position = cam.position + cam.forward() * step;
            st.pivot_dist = (st.pivot_dist - step).max(0.5);
        }
    }
    if scroll == egui::Vec2::ZERO {
        return;
    }
    if shift {
        let (_, r, u) = cam.basis();
        let k = 0.002 * st.pivot_dist.max(1.0);
        let s = raw_scroll(ui); cam.position = cam.position - r * (s.x * k) + u * (s.y * k);
    } else if cmd {
        let step = scroll.y * 0.002 * st.pivot_dist.max(1.0);
        cam.position = cam.position + cam.forward() * step;
        st.pivot_dist = (st.pivot_dist - step).max(0.5);
    } else {
        let p = pivot.unwrap_or(cam.position + cam.forward() * st.pivot_dist);
        let dist = (p - cam.position).length().max(0.5);
        cam.yaw -= scroll.x * 0.004;
        cam.pitch = (cam.pitch + scroll.y * 0.004).clamp(-1.5, 1.5);
        cam.position = p - cam.forward() * dist;
        st.pivot_dist = dist;
    }
}

#[allow(clippy::too_many_arguments)]
fn gizmo(
    ui: &egui::Ui,
    resp: &egui::Response,
    cam: &Camera,
    gz: &mut Gizmo,
    scene: &mut Scene,
    i: usize,
    mods: egui::Modifiers,
    primary_down: bool,
    press: Option<Pos2>,
    hover: Option<Pos2>,
) -> bool {
    let rect = resp.rect;
    let proj = |p: Vec3| {
        cam.project(p, rect.width(), rect.height()).map(|(x, y)| rect.min + egui::vec2(x, y))
    };
    let c = scene.objects[i].shape.position();
    let Some(cs) = proj(c) else { return false; };
    let is_plane = matches!(scene.objects[i].shape, Shape::Plane { .. });
    let len = if cam.is_ortho() {
        cam.ortho_size * 0.3
    } else {
        (c - cam.position).length().max(0.5) * 0.2
    };
    let axes = [Vec3::new(1.0, 0.0, 0.0), Vec3::new(0.0, 1.0, 0.0), Vec3::new(0.0, 0.0, 1.0)];
    let cols = [
        Color32::from_rgb(235, 70, 70),
        Color32::from_rgb(90, 210, 90),
        Color32::from_rgb(80, 140, 255),
    ];
    let ends: Vec<Option<Pos2>> = axes.iter().map(|a| proj(c + *a * len)).collect();
    let show = !(gz.mode == Mode::Scale && is_plane);
    let near = |p: Pos2, k: usize| ends[k].map(|e| seg_dist(p, cs, e) < 10.0).unwrap_or(false);
    let hovered_axis = if show { hover.and_then(|p| (0..3).find(|&k| near(p, k))) } else { None };

    let start = resp.drag_started_by(egui::PointerButton::Primary);
    if show && gz.active.is_none() && start && !mods.alt && !mods.ctrl {
        if let Some(k) = press.and_then(|p| (0..3).find(|&k| near(p, k))) {
            gz.active = Some(k);
            gz.accum = 0.0;
            gz.start = c;
            match &scene.objects[i].shape {
                Shape::Cuboid { size, .. } if gz.mode == Mode::Scale => gz.start = *size,
                Shape::Sphere { radius, .. } => gz.start_r = *radius,
                _ => {}
            }
        }
    }
    if !primary_down { gz.active = None; }

    if let (Some(k), true) = (gz.active, primary_down) {
        if let Some(e) = ends[k] {
            let s = e - cs;
            let sl = s.length();
            if sl > 1.0 {
                let d = resp.drag_delta();
                gz.accum += (d.x * s.x + d.y * s.y) / sl * (len / sl);
                let snap = gz.snap || mods.command;
                let sm = snap_move(); let q = |v: f32| if snap { (v / sm).round() * sm } else { v };
                let obj = &mut scene.objects[i];
                match gz.mode { Mode::Rotate => {}
                    Mode::Move => {
                        let mut p = gz.start;
                        set(&mut p, k, q(get(gz.start, k) + gz.accum));
                        obj.shape.set_position(p);
                    }
                    Mode::Scale => match &mut obj.shape {
                        Shape::Cuboid { size, .. } => {
                            set(size, k, q(get(gz.start, k) + gz.accum).max(0.05));
                        }
                        Shape::Sphere { radius, .. } => {
                            *radius = q(gz.start_r + gz.accum).max(0.05);
                        }
                        _ => {}
                    },
                }
            }
        }
    }

    if show {
        let painter = ui.painter_at(rect);
        for k in 0..3 {
            let Some(e) = ends[k] else { continue };
            let hot = gz.active == Some(k) || (gz.active.is_none() && hovered_axis == Some(k));
            let col = if hot { Color32::from_rgb(255, 220, 60) } else { cols[k] };
            let w: f32 = if hot { 5.0 } else { 3.0 };
            painter.line_segment([cs, e], Stroke::new(w, col));
            let dir = (e - cs).normalized();
            let perp = egui::vec2(-dir.y, dir.x);
            match gz.mode { Mode::Rotate => {}
                Mode::Move => {
                    let tri = vec![e + dir * 14.0, e + perp * 6.0, e - perp * 6.0];
                    painter.add(egui::Shape::convex_polygon(tri, col, Stroke::NONE));
                }
                Mode::Scale => {
                    let r = egui::Rect::from_center_size(e, egui::vec2(11.0, 11.0));
                    painter.rect_filled(r, 2.0, col);
                }
            }
        }
        painter.circle_filled(cs, 4.0, Color32::WHITE);
    }
    hovered_axis.is_some() || gz.active.is_some()
}


thread_local! {
    static CAP: std::cell::Cell<(usize, usize)> = const { std::cell::Cell::new((0, 0)) };
}

/// Puts the w*h render into a texture that only grows in 128 px steps, so the GPU
/// texture is almost never recreated (recreating it every frame caused the crash).
pub fn pad_image(px: &[u8], w: usize, h: usize) -> (egui::ColorImage, egui::Rect) {
    let (mut cw, mut ch) = CAP.with(|c| c.get());
    if w > cw || h > ch {
        cw = cw.max(w.div_ceil(128) * 128);
        ch = ch.max(h.div_ceil(128) * 128);
        CAP.with(|c| c.set((cw, ch)));
    }
    let mut img = egui::ColorImage::new([cw, ch], Color32::BLACK);
    for y in 0..h {
        let src = &px[y * w * 4..(y + 1) * w * 4];
        let dst = &mut img.pixels[y * cw..y * cw + w];
        for (x, d) in dst.iter_mut().enumerate() {
            let i = x * 4;
            *d = Color32::from_rgba_unmultiplied(src[i], src[i + 1], src[i + 2], src[i + 3]);
        }
    }
    let uv = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(w as f32 / cw as f32, h as f32 / ch as f32));
    (img, uv)
}

/// Rotate tool: drag a ring to turn the object around that axis
#[allow(clippy::too_many_arguments)]
fn rotate_gizmo(
    ui: &egui::Ui, resp: &egui::Response, cam: &Camera, gz: &mut Gizmo, scene: &mut Scene, i: usize,
    mods: egui::Modifiers, primary_down: bool, press: Option<Pos2>, hover: Option<Pos2>,
) -> bool {
    let rect = resp.rect;
    let proj = |p: Vec3| cam.project(p, rect.width(), rect.height()).map(|(x, y)| rect.min + egui::vec2(x, y));
    let c = scene.objects[i].shape.position();
    let Some(cs) = proj(c) else { return false };
    let r = if cam.is_ortho() { cam.ortho_size * 0.3 } else { (c - cam.position).length().max(0.5) * 0.2 };
    let rings: Vec<Vec<Pos2>> = (0..3).map(|k| {
        (0..=64).filter_map(|s| {
            let a = s as f32 / 64.0 * std::f32::consts::TAU;
            let (u, v) = (a.cos() * r, a.sin() * r);
            let off = match k { 0 => Vec3::new(0.0, u, v), 1 => Vec3::new(u, 0.0, v), _ => Vec3::new(u, v, 0.0) };
            proj(c + off)
        }).collect()
    }).collect();
    let near = |p: Pos2, k: usize| rings[k].windows(2).any(|w| seg_dist(p, w[0], w[1]) < 8.0);
    let hovered_axis = hover.and_then(|p| (0..3).find(|&k| near(p, k)));
    let angle = |p: Pos2| (p.y - cs.y).atan2(p.x - cs.x);

    if gz.active.is_none() && resp.drag_started_by(egui::PointerButton::Primary) && !mods.alt && !mods.ctrl {
        if let Some((k, p)) = press.and_then(|p| (0..3).find(|&k| near(p, k)).map(|k| (k, p))) {
            gz.active = Some(k);
            gz.start = scene.objects[i].rotation;
            gz.accum = 0.0;
            gz.start_r = angle(p);
        }
    }
    if !primary_down { gz.active = None; }

    if let (Some(k), true, Some(p)) = (gz.active, primary_down, hover) {
        let a = angle(p);
        let mut d = a - gz.start_r;
        if d > std::f32::consts::PI { d -= std::f32::consts::TAU; }
        if d < -std::f32::consts::PI { d += std::f32::consts::TAU; }
        gz.accum += d;
        gz.start_r = a;
        let axis = [Vec3::new(1.0, 0.0, 0.0), Vec3::new(0.0, 1.0, 0.0), Vec3::new(0.0, 0.0, 1.0)][k];
        let sign = if axis.dot(cam.position - c) > 0.0 { -1.0 } else { 1.0 };
        let mut deg = get(gz.start, k) + gz.accum.to_degrees() * sign;
        if gz.snap || mods.command { let sr = snap_rot(); deg = (deg / sr).round() * sr; }
        let mut rot = gz.start;
        set(&mut rot, k, ((deg + 180.0).rem_euclid(360.0)) - 180.0);
        scene.objects[i].rotation = rot;
    }

    let painter = ui.painter_at(rect);
    let cols = [Color32::from_rgb(235, 70, 70), Color32::from_rgb(90, 210, 90), Color32::from_rgb(80, 140, 255)];
    for k in 0..3 {
        let hot = gz.active == Some(k) || (gz.active.is_none() && hovered_axis == Some(k));
        let col = if hot { Color32::from_rgb(255, 220, 60) } else { cols[k] };
        painter.add(egui::Shape::line(rings[k].clone(), Stroke::new(if hot { 4.0_f32 } else { 2.5_f32 }, col)));
    }
    painter.circle_filled(cs, 4.0, Color32::WHITE);
    if let Some(k) = gz.active {
        let v = get(scene.objects[i].rotation, k);
        painter.text(cs + egui::vec2(12.0, -18.0), egui::Align2::LEFT_BOTTOM, format!("{v:.0}°"),
            egui::FontId::proportional(14.0), Color32::WHITE);
    }
    hovered_axis.is_some() || gz.active.is_some()
}

// ---------- customisable viewport toolbar ----------

#[derive(Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct BarCfg {
    pub compact: bool,
    pub collapsed: bool,
    pub show_snap: bool,
    pub show_trackpad: bool,
    pub show_speed: bool,
    pub show_help: bool,
    pub corner: u8,
    pub snap_move: f32,
    pub snap_rot: f32,
    pub opacity: f32,
}

impl Default for BarCfg {
    fn default() -> Self {
        Self { compact: false, collapsed: false, show_snap: true, show_trackpad: true, show_speed: true,
               show_help: true, corner: 0, snap_move: 0.25, snap_rot: 15.0, opacity: 0.95 }
    }
}

const BAR_FILE: &str = "editor_toolbar.json";
static BAR: std::sync::Mutex<Option<BarCfg>> = std::sync::Mutex::new(None);

pub fn bar_cfg() -> BarCfg {
    let mut g = BAR.lock().unwrap_or_else(|e| e.into_inner());
    g.get_or_insert_with(|| {
        std::fs::read_to_string(BAR_FILE).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
    }).clone()
}

fn set_bar_cfg(c: BarCfg) {
    if let Ok(s) = serde_json::to_string_pretty(&c) { let _ = std::fs::write(BAR_FILE, s); }
    *BAR.lock().unwrap_or_else(|e| e.into_inner()) = Some(c);
}

pub fn snap_move() -> f32 { bar_cfg().snap_move.max(0.001) }
pub fn snap_rot() -> f32 { bar_cfg().snap_rot.max(0.1) }

const CORNERS: [&str; 5] = ["Top left", "Top centre", "Top right", "Bottom left", "Bottom right"];

fn toolbar(ui: &egui::Ui, rect: egui::Rect, gz: &mut Gizmo, st: &mut CamState) {
    let mut c = bar_cfg();
    let before = c.clone();
    let (anchor, off) = match c.corner {
        1 => (egui::Align2::CENTER_TOP, egui::vec2(0.0, 8.0)),
        2 => (egui::Align2::RIGHT_TOP, egui::vec2(-12.0, 8.0)),
        3 => (egui::Align2::LEFT_BOTTOM, egui::vec2(12.0, -12.0)),
        4 => (egui::Align2::RIGHT_BOTTOM, egui::vec2(-12.0, -12.0)),
        _ => (egui::Align2::LEFT_TOP, egui::vec2(12.0, 36.0)),
    };
    let pos = anchor.pos_in_rect(&rect) + off;
    let tools = [(Mode::Move, "Move", "W"), (Mode::Rotate, "Rotate", "E"), (Mode::Scale, "Scale", "R")];

    egui::Area::new(egui::Id::new("editor_tools_bar")).fixed_pos(pos).pivot(anchor).show(ui.ctx(), |ui| {
        let fill = ui.visuals().window_fill.gamma_multiply(c.opacity.clamp(0.2, 1.0));
        egui::Frame::popup(ui.style()).fill(fill).inner_margin(6.0).show(ui, |ui| {
            if c.collapsed {
                let cur = tools.iter().find(|t| t.0 == gz.mode).map(|t| t.2).unwrap_or("W");
                if ui.button(format!("{cur} ▸")).on_hover_text("Show the toolbar").clicked() { c.collapsed = false; }
                return;
            }
            ui.horizontal(|ui| {
                for (m, name, key) in tools {
                    let label = if c.compact { key.to_string() } else { format!("{name} ({key})") };
                    ui.selectable_value(&mut gz.mode, m, label).on_hover_text(format!("{name} tool ({key})"));
                }
                if c.show_snap {
                    ui.separator();
                    let t = if c.compact { "Snap".to_string() } else { format!("Snap ({} m / {}°)", c.snap_move, c.snap_rot) };
                    ui.checkbox(&mut gz.snap, t).on_hover_text("Or hold Cmd while dragging");
                }
                if c.show_trackpad {
                    ui.checkbox(&mut st.trackpad, if c.compact { "Pad" } else { "Trackpad" })
                        .on_hover_text("Two fingers orbit, Shift pan, pinch zoom");
                }
                if c.show_speed {
                    ui.separator();
                    let t = if c.compact { format!("{:.1}", st.speed) } else { format!("Fly speed {:.1}", st.speed) };
                    ui.label(t).on_hover_text("Scroll while flying to change");
                }
                ui.separator();
                ui.menu_button("⚙", |ui| {
                    ui.checkbox(&mut c.compact, "Compact");
                    ui.separator();
                    ui.label("Show");
                    ui.checkbox(&mut c.show_snap, "Snap");
                    ui.checkbox(&mut c.show_trackpad, "Trackpad");
                    ui.checkbox(&mut c.show_speed, "Fly speed");
                    ui.checkbox(&mut c.show_help, "Help line");
                    ui.separator();
                    ui.label("Position");
                    for (i, n) in CORNERS.iter().enumerate() { ui.radio_value(&mut c.corner, i as u8, *n); }
                    ui.separator();
                    ui.add(egui::Slider::new(&mut c.snap_move, 0.05..=5.0).logarithmic(true).text("move/scale snap (m)"));
                    ui.add(egui::Slider::new(&mut c.snap_rot, 1.0..=90.0).text("rotate snap (°)"));
                    ui.add(egui::Slider::new(&mut c.opacity, 0.2..=1.0).text("opacity"));
                    ui.separator();
                    if ui.button("Reset toolbar").clicked() { c = BarCfg::default(); ui.close_menu(); }
                });
                if ui.small_button("–").on_hover_text("Collapse the toolbar").clicked() { c.collapsed = true; }
            });
            if c.show_help && !c.compact {
                let help = "Trackpad: 2 fingers orbit, Shift pan, pinch zoom | Ctrl+drag look, Ctrl+WASD fly | F focus | Cmd+drag snap";
                ui.label(egui::RichText::new(help).small().weak());
            }
        });
    });
    if c != before { set_bar_cfg(c); }
}

/// Trackpad movement before egui turns Shift+scroll into sideways-only scrolling
fn raw_scroll(ui: &egui::Ui) -> egui::Vec2 {
    ui.input(|i| i.events.iter().fold(egui::Vec2::ZERO, |acc, e| match e {
        egui::Event::MouseWheel { unit, delta, .. } => acc + match unit {
            egui::MouseWheelUnit::Point => *delta,
            egui::MouseWheelUnit::Line => *delta * 40.0,
            egui::MouseWheelUnit::Page => *delta * 400.0,
        },
        _ => acc,
    }))
}
