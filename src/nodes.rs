//! Visual scripting: node graphs that compile to Rhai code.
use eframe::egui::{self, Color32, Pos2, Rect, Sense, Stroke, Vec2};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Kind {
    OnStart, OnUpdate, OnKey,
    Print, Move, SetPos, SetColor, Spawn, Destroy, SetVar, AddVar, If,
    Time, Dt, GetVar, Add, Sub, Mul, Div, Sin, Greater, Less, KeyDown, ObjX, ObjY, ObjZ, Distance, Random,
}

impl Kind {
    pub const ALL: [Kind; 28] = [
        Kind::OnStart, Kind::OnUpdate, Kind::OnKey,
        Kind::Print, Kind::Move, Kind::SetPos, Kind::SetColor, Kind::Spawn, Kind::Destroy, Kind::SetVar, Kind::AddVar,
        Kind::If, Kind::Greater, Kind::Less, Kind::KeyDown,
        Kind::Time, Kind::Dt, Kind::GetVar, Kind::Add, Kind::Sub, Kind::Mul, Kind::Div, Kind::Sin,
        Kind::ObjX, Kind::ObjY, Kind::ObjZ, Kind::Distance, Kind::Random,
    ];
}

/// Exec = flow ("then do this"), Val = a value you can wire or type, Text = a typed name
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Pin { Exec, Val, Text }
use Pin::*;

pub struct Spec {
    pub title: &'static str,
    pub cat: usize,
    pub ins: &'static [(&'static str, Pin)],
    pub outs: &'static [(&'static str, Pin)],
    pub defaults: &'static [&'static str],
}

pub const CATS: [&str; 4] = ["Events", "Actions", "Values", "Logic"];
const CAT_COLORS: [Color32; 4] = [
    Color32::from_rgb(170, 60, 60), Color32::from_rgb(60, 100, 170),
    Color32::from_rgb(60, 140, 80), Color32::from_rgb(130, 70, 160),
];
const VAL_COLOR: Color32 = Color32::from_rgb(120, 220, 120);
const W: f32 = 180.0;
const HEADER: f32 = 22.0;
const ROW: f32 = 22.0;

pub fn spec(k: Kind) -> Spec {
    let s = |title, cat, ins, outs, defaults| Spec { title, cat, ins, outs, defaults };
    match k {
        Kind::OnStart => s("On Start", 0, &[], &[("then", Exec)], &[]),
        Kind::OnUpdate => s("Every Frame", 0, &[], &[("then", Exec)], &[]),
        Kind::OnKey => s("While Key Held", 0, &[("key", Text)], &[("then", Exec)], &["Space"]),
        Kind::Print => s("Print", 1, &[("", Exec), ("value", Val)], &[("next", Exec)], &["", "Hello!"]),
        Kind::Move => s("Move (per second)", 1, &[("", Exec), ("object", Text), ("x", Val), ("y", Val), ("z", Val)],
                        &[("next", Exec)], &["", "Crate", "0", "0", "0"]),
        Kind::SetPos => s("Set Position", 1, &[("", Exec), ("object", Text), ("x", Val), ("y", Val), ("z", Val)],
                          &[("next", Exec)], &["", "Crate", "0", "1", "0"]),
        Kind::SetColor => s("Set Colour", 1, &[("", Exec), ("object", Text), ("r", Val), ("g", Val), ("b", Val)],
                            &[("next", Exec)], &["", "Crate", "1", "0.5", "0.2"]),
        Kind::Spawn => s("Spawn Sphere", 1, &[("", Exec), ("name", Text), ("x", Val), ("y", Val), ("z", Val), ("radius", Val)],
                         &[("next", Exec)], &["", "Ball", "0", "3", "-5", "0.4"]),
        Kind::Destroy => s("Destroy", 1, &[("", Exec), ("object", Text)], &[("next", Exec)], &["", "Crate"]),
        Kind::SetVar => s("Set Variable", 1, &[("", Exec), ("var", Text), ("value", Val)], &[("next", Exec)], &["", "score", "0"]),
        Kind::AddVar => s("Add To Variable", 1, &[("", Exec), ("var", Text), ("amount", Val)], &[("next", Exec)], &["", "score", "1"]),
        Kind::If => s("If", 3, &[("", Exec), ("condition", Val)], &[("then", Exec), ("else", Exec)], &["", "true"]),
        Kind::Greater => s("A > B", 3, &[("a", Val), ("b", Val)], &[("result", Val)], &["0", "0"]),
        Kind::Less => s("A < B", 3, &[("a", Val), ("b", Val)], &[("result", Val)], &["0", "0"]),
        Kind::KeyDown => s("Key Down?", 3, &[("key", Text)], &[("held", Val)], &["W"]),
        Kind::Time => s("Time", 2, &[], &[("seconds", Val)], &[]),
        Kind::Dt => s("Delta Time", 2, &[], &[("dt", Val)], &[]),
        Kind::GetVar => s("Get Variable", 2, &[("var", Text)], &[("value", Val)], &["score"]),
        Kind::Add => s("Add", 2, &[("a", Val), ("b", Val)], &[("a+b", Val)], &["0", "0"]),
        Kind::Sub => s("Subtract", 2, &[("a", Val), ("b", Val)], &[("a-b", Val)], &["0", "0"]),
        Kind::Mul => s("Multiply", 2, &[("a", Val), ("b", Val)], &[("a*b", Val)], &["1", "1"]),
        Kind::Div => s("Divide", 2, &[("a", Val), ("b", Val)], &[("a/b", Val)], &["1", "1"]),
        Kind::Sin => s("Sine", 2, &[("x", Val)], &[("sin", Val)], &["0"]),
        Kind::ObjX => s("Object X", 2, &[("object", Text)], &[("x", Val)], &["Crate"]),
        Kind::ObjY => s("Object Y", 2, &[("object", Text)], &[("y", Val)], &["Crate"]),
        Kind::ObjZ => s("Object Z", 2, &[("object", Text)], &[("z", Val)], &["Crate"]),
        Kind::Distance => s("Distance", 2, &[("a", Text), ("b", Text)], &[("dist", Val)], &["Crate", "Mirror"]),
        Kind::Random => s("Random 0-1", 2, &[], &[("value", Val)], &[]),
    }
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Node { pub id: u32, pub kind: Kind, pub pos: [f32; 2], pub values: Vec<String> }

#[derive(Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Link { pub from: u32, pub out: usize, pub to: u32, pub inp: usize }

#[derive(Default, Clone)]
pub struct GraphUi { pub pan: Vec2, pub menu_pos: Vec2, pub wire: Option<(u32, usize, Pin)> }

#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Graph {
    pub nodes: Vec<Node>,
    pub links: Vec<Link>,
    pub next_id: u32,
    #[serde(skip)] pub ui: GraphUi,
}

impl Graph {
    pub fn node(&self, id: u32) -> Option<&Node> { self.nodes.iter().find(|n| n.id == id) }

    pub fn add(&mut self, kind: Kind, pos: [f32; 2]) -> u32 {
        let id = self.next_id;
        self.next_id += 1;
        let values = spec(kind).defaults.iter().map(|d| d.to_string()).collect();
        self.nodes.push(Node { id, kind, pos, values });
        id
    }

    pub fn connect(&mut self, from: u32, out: usize, to: u32, inp: usize, pin: Pin) {
        if pin == Exec { self.links.retain(|l| !(l.from == from && l.out == out)); }
        else { self.links.retain(|l| !(l.to == to && l.inp == inp)); }
        self.links.push(Link { from, out, to, inp });
    }

    /// Example: the crate sways side to side, P prints a message
    pub fn demo() -> Graph {
        let mut g = Graph::default();
        let upd = g.add(Kind::OnUpdate, [20.0, 20.0]);
        let mv = g.add(Kind::Move, [240.0, 20.0]);
        let time = g.add(Kind::Time, [20.0, 160.0]);
        let sin = g.add(Kind::Sin, [20.0, 240.0]);
        g.connect(upd, 0, mv, 0, Exec);
        g.connect(time, 0, sin, 0, Val);
        g.connect(sin, 0, mv, 2, Val);
        let key = g.add(Kind::OnKey, [480.0, 20.0]);
        let pr = g.add(Kind::Print, [480.0, 120.0]);
        g.nodes.iter_mut().find(|n| n.id == key).unwrap().values[0] = "P".into();
        g.nodes.iter_mut().find(|n| n.id == pr).unwrap().values[1] = "You pressed P!".into();
        g.connect(key, 0, pr, 0, Exec);
        g
    }
}

// ---------- compiler: graph -> Rhai code ----------
fn literal(s: &str) -> String {
    let t = s.trim();
    if let Ok(f) = t.parse::<f64>() { return format!("{:?}", f); }
    if t == "true" || t == "false" { return t.to_string(); }
    format!("{:?}", t)
}

fn text(n: &Node, i: usize) -> String { format!("{:?}", n.values.get(i).map(|s| s.trim()).unwrap_or("")) }

fn expr(g: &Graph, n: &Node, i: usize, depth: u32) -> String {
    if depth > 40 { return "0.0".into(); }
    if let Some(l) = g.links.iter().find(|l| l.to == n.id && l.inp == i) {
        if let Some(src) = g.node(l.from) { return value_expr(g, src, depth + 1); }
    }
    literal(n.values.get(i).map(|s| s.as_str()).unwrap_or("0"))
}

fn value_expr(g: &Graph, n: &Node, d: u32) -> String {
    let e = |i| expr(g, n, i, d);
    match n.kind {
        Kind::Time => "time()".into(),
        Kind::Dt => "dt".into(),
        Kind::Random => "rand()".into(),
        Kind::GetVar => format!("get({}, 0.0)", text(n, 0)),
        Kind::Add => format!("({} + {})", e(0), e(1)),
        Kind::Sub => format!("({} - {})", e(0), e(1)),
        Kind::Mul => format!("({} * {})", e(0), e(1)),
        Kind::Div => format!("({} / {})", e(0), e(1)),
        Kind::Sin => format!("sin({})", e(0)),
        Kind::Greater => format!("({} > {})", e(0), e(1)),
        Kind::Less => format!("({} < {})", e(0), e(1)),
        Kind::KeyDown => format!("key({})", text(n, 0)),
        Kind::ObjX => format!("get_x({})", text(n, 0)),
        Kind::ObjY => format!("get_y({})", text(n, 0)),
        Kind::ObjZ => format!("get_z({})", text(n, 0)),
        Kind::Distance => format!("distance({}, {})", text(n, 0), text(n, 1)),
        _ => "0.0".into(),
    }
}

fn next<'a>(g: &'a Graph, id: u32, out: usize) -> Option<&'a Node> {
    g.links.iter().find(|l| l.from == id && l.out == out).and_then(|l| g.node(l.to))
}

fn chain(g: &Graph, id: u32, out: usize, ind: usize, depth: u32) -> String {
    let mut s = String::new();
    let mut cur = next(g, id, out);
    let mut steps = 0;
    while let Some(n) = cur {
        steps += 1;
        if steps > 300 || depth > 30 { break; } // stops loops in the graph
        s += &stmt(g, n, ind, depth);
        cur = if n.kind == Kind::If { None } else { next(g, n.id, 0) };
    }
    s
}

fn stmt(g: &Graph, n: &Node, ind: usize, depth: u32) -> String {
    let pad = "    ".repeat(ind);
    let v = |i| expr(g, n, i, 0);
    let t = |i| text(n, i);
    let line = match n.kind {
        Kind::Print => format!("print({});", v(1)),
        Kind::Move => format!("move_by({}, {} * dt, {} * dt, {} * dt);", t(1), v(2), v(3), v(4)),
        Kind::SetPos => format!("set_pos({}, {}, {}, {});", t(1), v(2), v(3), v(4)),
        Kind::SetColor => format!("set_color({}, {}, {}, {});", t(1), v(2), v(3), v(4)),
        Kind::Spawn => format!("spawn_sphere({}, {}, {}, {}, {});", t(1), v(2), v(3), v(4), v(5)),
        Kind::Destroy => format!("destroy({});", t(1)),
        Kind::SetVar => format!("set({}, {});", t(1), v(2)),
        Kind::AddVar => format!("set({0}, get({0}, 0.0) + {1});", t(1), v(2)),
        Kind::If => {
            return format!("{pad}if {} {{\n{}{pad}}} else {{\n{}{pad}}}\n", v(1),
                chain(g, n.id, 0, ind + 1, depth + 1), chain(g, n.id, 1, ind + 1, depth + 1));
        }
        _ => return String::new(),
    };
    format!("{pad}{line}\n")
}

pub fn compile(g: &Graph) -> String {
    let (mut start, mut update) = (String::new(), String::new());
    for n in &g.nodes {
        match n.kind {
            Kind::OnStart => start += &chain(g, n.id, 0, 1, 0),
            Kind::OnUpdate => update += &chain(g, n.id, 0, 1, 0),
            Kind::OnKey => update += &format!("    if key({}) {{\n{}    }}\n", text(n, 0), chain(g, n.id, 0, 2, 0)),
            _ => {}
        }
    }
    format!("// Generated from a node graph\nfn on_start() {{\n    let dt = 0.0;\n{start}}}\n\nfn on_update(dt) {{\n{update}}}\n")
}

// ---------- node editor UI ----------
fn in_pos(n: &Node, i: usize, origin: Vec2) -> Pos2 {
    Pos2::new(n.pos[0], n.pos[1] + HEADER + i as f32 * ROW + ROW * 0.5) + origin
}
fn out_pos(n: &Node, o: usize, origin: Vec2) -> Pos2 {
    let ni = spec(n.kind).ins.len();
    Pos2::new(n.pos[0] + W, n.pos[1] + HEADER + (ni + o) as f32 * ROW + ROW * 0.5) + origin
}

fn wire(p: &egui::Painter, a: Pos2, b: Pos2, c: Color32) {
    let dx = ((b.x - a.x).abs() * 0.5).max(40.0);
    let pts = [a, a + Vec2::new(dx, 0.0), b - Vec2::new(dx, 0.0), b];
    p.add(egui::epaint::CubicBezierShape::from_points_stroke(pts, false, Color32::TRANSPARENT, Stroke::new(2.5, c)));
}

/// Draws and edits a graph. Right-click empty space to add nodes, drag from a pin on the right
/// side of a node to a pin on the left of another to connect, click a connected input to cut it.
pub fn editor(ui: &mut egui::Ui, g: &mut Graph) {
    let (rect, bg) = ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 4.0, Color32::from_rgb(28, 26, 32));
    let step = 24.0;
    let grid = Stroke::new(1.0, Color32::from_gray(40));
    let mut x = rect.left() + g.ui.pan.x.rem_euclid(step);
    while x < rect.right() { painter.line_segment([Pos2::new(x, rect.top()), Pos2::new(x, rect.bottom())], grid); x += step; }
    let mut y = rect.top() + g.ui.pan.y.rem_euclid(step);
    while y < rect.bottom() { painter.line_segment([Pos2::new(rect.left(), y), Pos2::new(rect.right(), y)], grid); y += step; }

    if bg.dragged() { g.ui.pan += bg.drag_delta(); }
    if bg.secondary_clicked() {
        if let Some(p) = bg.interact_pointer_pos() { g.ui.menu_pos = p - rect.min - g.ui.pan; }
    }
    let mut add = None;
    bg.context_menu(|ui| {
        ui.label("Add node");
        for (ci, cat) in CATS.iter().enumerate() {
            ui.menu_button(*cat, |ui| {
                for k in Kind::ALL {
                    let s = spec(k);
                    if s.cat == ci && ui.button(s.title).clicked() { add = Some(k); ui.close_menu(); }
                }
            });
        }
    });
    if let Some(k) = add { let p = g.ui.menu_pos; g.add(k, [p.x, p.y]); }

    let origin = rect.min.to_vec2() + g.ui.pan;
    for l in &g.links {
        if let (Some(a), Some(b)) = (g.node(l.from), g.node(l.to)) {
            let exec = spec(a.kind).outs.get(l.out).map(|o| o.1 == Exec).unwrap_or(false);
            wire(&painter, out_pos(a, l.out, origin), in_pos(b, l.inp, origin), if exec { Color32::WHITE } else { VAL_COLOR });
        }
    }

    let linked: HashSet<(u32, usize)> = g.links.iter().map(|l| (l.to, l.inp)).collect();
    let mut inputs: Vec<(Rect, u32, usize, Pin)> = Vec::new();
    let (mut delete, mut unlink, mut start_wire) = (None, None, None);
    let small = egui::FontId::proportional(12.0);

    for node in g.nodes.iter_mut() {
        let s = spec(node.kind);
        let nid = node.id;
        if node.values.len() < s.ins.len() { node.values.resize(s.ins.len(), String::new()); }
        let tl = Pos2::new(node.pos[0], node.pos[1]) + origin;
        let h = HEADER + (s.ins.len() + s.outs.len()) as f32 * ROW + 6.0;
        let body = Rect::from_min_size(tl, Vec2::new(W, h));
        if !rect.intersects(body) { continue; }

        painter.rect_filled(body, 6.0, Color32::from_rgb(52, 50, 60));
        let head = Rect::from_min_size(tl, Vec2::new(W, HEADER));
        let round = egui::Rounding { nw: 6.0, ne: 6.0, sw: 0.0, se: 0.0 };
        painter.rect_filled(head, round, CAT_COLORS[s.cat]);
        painter.text(head.left_center() + Vec2::new(8.0, 0.0), egui::Align2::LEFT_CENTER, s.title,
            egui::FontId::proportional(13.0), Color32::WHITE);
        let hr = ui.interact(head, ui.id().with(("head", nid)), Sense::click_and_drag());
        if hr.dragged() { node.pos[0] += hr.drag_delta().x; node.pos[1] += hr.drag_delta().y; }
        hr.context_menu(|ui| { if ui.button("Delete node").clicked() { delete = Some(nid); ui.close_menu(); } });

        for (i, (label, pin)) in s.ins.iter().enumerate() {
            let pp = in_pos(node, i, origin);
            if *pin != Text {
                let c = if *pin == Exec { Color32::WHITE } else { VAL_COLOR };
                if linked.contains(&(nid, i)) { painter.circle_filled(pp, 5.0, c); }
                else { painter.circle_stroke(pp, 5.0, Stroke::new(1.5, c)); }
                let pr = Rect::from_center_size(pp, Vec2::splat(14.0));
                inputs.push((pr, nid, i, *pin));
                let r = ui.interact(pr, ui.id().with(("in", nid, i)), Sense::click());
                if r.clicked() && linked.contains(&(nid, i)) { unlink = Some((nid, i)); }
            }
            painter.text(pp + Vec2::new(10.0, 0.0), egui::Align2::LEFT_CENTER, *label, small.clone(), Color32::from_gray(200));
            if *pin != Exec && !linked.contains(&(nid, i)) {
                let fr = Rect::from_min_size(Pos2::new(tl.x + 62.0, pp.y - 9.0), Vec2::new(W - 70.0, 18.0));
                ui.put(fr, egui::TextEdit::singleline(&mut node.values[i])
                    .id(egui::Id::new(("field", nid, i))).font(egui::TextStyle::Small));
            }
        }
        for (o, (label, pin)) in s.outs.iter().enumerate() {
            let pp = out_pos(node, o, origin);
            let c = if *pin == Exec { Color32::WHITE } else { VAL_COLOR };
            painter.circle_filled(pp, 5.0, c);
            painter.text(pp - Vec2::new(10.0, 0.0), egui::Align2::RIGHT_CENTER, *label, small.clone(), Color32::from_gray(200));
            let pr = Rect::from_center_size(pp, Vec2::splat(14.0));
            let r = ui.interact(pr, ui.id().with(("out", nid, o)), Sense::drag());
            if r.drag_started() { start_wire = Some((nid, o, *pin)); }
        }
    }

    if let Some(w) = start_wire { g.ui.wire = Some(w); }
    if let Some((nid, o, pin)) = g.ui.wire {
        let pointer = ui.ctx().pointer_latest_pos();
        if let (Some(n), Some(p)) = (g.node(nid), pointer) {
            wire(&painter, out_pos(n, o, origin), p, if pin == Exec { Color32::WHITE } else { VAL_COLOR });
        }
        if ui.input(|i| i.pointer.any_released()) {
            if let Some(p) = pointer {
                if let Some(&(_, to, inp, ipin)) = inputs.iter().find(|(r, ..)| r.expand(4.0).contains(p)) {
                    if ipin == pin && to != nid { g.connect(nid, o, to, inp, pin); }
                }
            }
            g.ui.wire = None;
        }
    }
    if let Some((n, i)) = unlink { g.links.retain(|l| !(l.to == n && l.inp == i)); }
    if let Some(id) = delete {
        g.nodes.retain(|n| n.id != id);
        g.links.retain(|l| l.from != id && l.to != id);
    }
}
