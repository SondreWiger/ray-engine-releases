// Story tab: dialogue node editor, quests, items, cutscenes, triggers
use crate::camera::Camera;
use crate::scene::Scene;
use crate::story::*;
use eframe::egui::{self, Color32, Pos2, Rect, RichText, Sense, Stroke, Vec2};

#[derive(Default)]
pub struct StoryUi {
    tab: u8,
    dlg: usize,
    node: Option<usize>,
    pan: Vec2,
    link: Option<(usize, usize)>,
    quest: usize,
    item: usize,
    cut: usize,
    trig: usize,
}

pub struct Names {
    objects: Vec<String>,
    items: Vec<String>,
    quests: Vec<String>,
    dialogues: Vec<String>,
    cutscenes: Vec<String>,
    flags: Vec<String>,
    cam: ([f32; 3], f32, f32),
}

fn push_flags(list: &[Action], out: &mut Vec<String>) {
    for a in list {
        if let Action::SetFlag { flag, .. } = a { out.push(flag.clone()); }
    }
}

fn names(story: &Story, scene: &Scene, cam: &Camera) -> Names {
    let mut flags = Vec::new();
    for t in &story.triggers {
        push_flags(&t.actions, &mut flags);
        flags.push(t.cond.flag.clone());
        if let When::FlagSet { flag } = &t.when { flags.push(flag.clone()); }
    }
    for d in &story.dialogues {
        for nd in &d.nodes {
            push_flags(&nd.actions, &mut flags);
            for c in &nd.choices {
                push_flags(&c.actions, &mut flags);
                flags.push(c.cond.flag.clone());
            }
        }
    }
    for c in &story.cutscenes {
        for s in &c.steps {
            if let Action::SetFlag { flag, .. } = &s.action { flags.push(flag.clone()); }
        }
    }
    flags.retain(|f| !f.is_empty());
    flags.sort();
    flags.dedup();
    let p = cam.position;
    Names {
        objects: scene.objects.iter().map(|o| o.name.clone()).collect(),
        items: story.items.iter().map(|i| i.name.clone()).collect(),
        quests: story.quests.iter().map(|q| q.name.clone()).collect(),
        dialogues: story.dialogues.iter().map(|d| d.name.clone()).collect(),
        cutscenes: story.cutscenes.iter().map(|c| c.name.clone()).collect(),
        flags,
        cam: ([p.x, p.y, p.z], cam.yaw, cam.pitch),
    }
}

/// Text field + a "pick" menu with existing names
fn pick(ui: &mut egui::Ui, v: &mut String, opts: &[String], hint: &str) {
    ui.add(egui::TextEdit::singleline(v).hint_text(hint).desired_width(120.0));
    if !opts.is_empty() {
        ui.menu_button("pick", |ui| {
            for o in opts {
                if ui.button(o).clicked() { *v = o.clone(); ui.close_menu(); }
            }
        });
    }
}

fn v3(ui: &mut egui::Ui, v: &mut [f32; 3]) {
    ui.add(egui::DragValue::new(&mut v[0]).speed(0.05).prefix("x "));
    ui.add(egui::DragValue::new(&mut v[1]).speed(0.05).prefix("y "));
    ui.add(egui::DragValue::new(&mut v[2]).speed(0.05).prefix("z "));
}

fn action_ui(ui: &mut egui::Ui, a: &mut Action, n: &Names) {
    let mut k = a.kind();
    egui::ComboBox::from_id_source("kind").selected_text(Action::KINDS[k]).show_ui(ui, |ui| {
        for (i, name) in Action::KINDS.iter().enumerate() { ui.selectable_value(&mut k, i, *name); }
    });
    if k != a.kind() { *a = Action::make(k); }
    match a {
        Action::Nothing => {}
        Action::Message { text } => { ui.add(egui::TextEdit::singleline(text).desired_width(220.0)); }
        Action::SetFlag { flag, value } => { pick(ui, flag, &n.flags, "flag"); ui.checkbox(value, "true"); }
        Action::GiveItem { item } | Action::TakeItem { item } => pick(ui, item, &n.items, "item"),
        Action::StartQuest { quest } => pick(ui, quest, &n.quests, "quest"),
        Action::CompleteObjective { quest, objective } => {
            pick(ui, quest, &n.quests, "quest");
            ui.add(egui::DragValue::new(objective).prefix("objective "));
        }
        Action::StartDialogue { name } => pick(ui, name, &n.dialogues, "dialogue"),
        Action::PlayCutscene { name } => pick(ui, name, &n.cutscenes, "cutscene"),
        Action::Show { object } | Action::Hide { object } => pick(ui, object, &n.objects, "object"),
        Action::MoveBy { object, by, secs } => {
            pick(ui, object, &n.objects, "object");
            ui.label("by");
            v3(ui, by);
            ui.add(egui::DragValue::new(secs).speed(0.05).range(0.0..=60.0).suffix(" s"));
        }
        Action::CameraTo { pos, yaw, pitch, secs } => {
            v3(ui, pos);
            let mut y = yaw.to_degrees();
            let mut p = pitch.to_degrees();
            if ui.add(egui::DragValue::new(&mut y).suffix(" yaw")).changed() { *yaw = y.to_radians(); }
            if ui.add(egui::DragValue::new(&mut p).suffix(" pitch")).changed() { *pitch = p.to_radians(); }
            ui.add(egui::DragValue::new(secs).speed(0.05).range(0.0..=60.0).suffix(" s"));
            if ui.small_button("use current view").clicked() {
                *pos = n.cam.0;
                *yaw = n.cam.1;
                *pitch = n.cam.2;
            }
        }
        Action::Fade { to, secs } => {
            ui.add(egui::Slider::new(to, 0.0..=1.0).text("black"));
            ui.add(egui::DragValue::new(secs).speed(0.05).range(0.0..=60.0).suffix(" s"));
        }
    }
}

fn actions_ui(ui: &mut egui::Ui, list: &mut Vec<Action>, n: &Names, label: &str) {
    ui.label(RichText::new(label).strong());
    let mut remove = None;
    for (i, a) in list.iter_mut().enumerate() {
        ui.push_id(("action", i), |ui| {
            ui.horizontal_wrapped(|ui| {
                if ui.small_button("x").clicked() { remove = Some(i); }
                action_ui(ui, a, n);
            });
        });
    }
    if let Some(i) = remove { list.remove(i); }
    if ui.small_button("+ Action").clicked() { list.push(Action::make(1)); }
}

fn cond_ui(ui: &mut egui::Ui, c: &mut Cond, n: &Names) {
    ui.horizontal_wrapped(|ui| {
        ui.label("Only if flag");
        pick(ui, &mut c.flag, &n.flags, "(any)");
        ui.checkbox(&mut c.flag_is, "is true");
        ui.label("and player has");
        pick(ui, &mut c.item, &n.items, "(any item)");
    });
}

fn list_ui<T>(
    ui: &mut egui::Ui,
    items: &mut Vec<T>,
    sel: &mut usize,
    name: impl Fn(&T) -> String,
    make: impl Fn(usize) -> T,
    what: &str,
) {
    ui.horizontal_wrapped(|ui| {
        for (i, it) in items.iter().enumerate() {
            if ui.selectable_label(*sel == i, name(it)).clicked() { *sel = i; }
        }
        if ui.button(format!("+ {what}")).clicked() {
            items.push(make(items.len()));
            *sel = items.len() - 1;
        }
        if !items.is_empty() && ui.button("Delete").clicked() {
            let i = (*sel).min(items.len() - 1);
            items.remove(i);
            *sel = i.saturating_sub(1);
        }
    });
    ui.separator();
}

pub fn show(ui: &mut egui::Ui, story: &mut Story, st: &mut StoryUi, scene: &Scene, cam: &Camera) {
    let n = names(story, scene, cam);
    ui.horizontal(|ui| {
        for (i, t) in ["Dialogues", "Quests", "Items", "Cutscenes", "Triggers"].iter().enumerate() {
            ui.selectable_value(&mut st.tab, i as u8, *t);
        }
    });
    ui.separator();
    match st.tab {
        0 => dialogues(ui, story, st, &n),
        1 => quests(ui, story, st),
        2 => items(ui, story, st),
        3 => cutscenes(ui, story, st, &n),
        _ => triggers(ui, story, st, &n),
    }
}

fn quests(ui: &mut egui::Ui, story: &mut Story, st: &mut StoryUi) {
    list_ui(ui, &mut story.quests, &mut st.quest, |q| q.name.clone(),
        |i| Quest { name: format!("Quest {}", i + 1), ..Default::default() }, "Quest");
    let Some(q) = story.quests.get_mut(st.quest) else { ui.label("No quests yet."); return; };
    ui.horizontal(|ui| { ui.label("Name"); ui.text_edit_singleline(&mut q.name); });
    ui.label("Description");
    ui.add(egui::TextEdit::multiline(&mut q.description).desired_rows(2).desired_width(f32::INFINITY));
    ui.label(RichText::new("Objectives (finish one with the action Complete objective + its number)").strong());
    let mut rm = None;
    for (i, o) in q.objectives.iter_mut().enumerate() {
        ui.horizontal(|ui| {
            ui.label(format!("{i}"));
            ui.add(egui::TextEdit::singleline(o).desired_width(260.0));
            if ui.small_button("x").clicked() { rm = Some(i); }
        });
    }
    if let Some(i) = rm { q.objectives.remove(i); }
    if ui.small_button("+ Objective").clicked() { q.objectives.push("Do something".into()); }
}

fn items(ui: &mut egui::Ui, story: &mut Story, st: &mut StoryUi) {
    list_ui(ui, &mut story.items, &mut st.item, |i| i.name.clone(),
        |i| ItemDef { name: format!("Item {}", i + 1), color: [0.9, 0.7, 0.3], ..Default::default() }, "Item");
    let Some(it) = story.items.get_mut(st.item) else { ui.label("No items yet."); return; };
    ui.horizontal(|ui| {
        ui.label("Name");
        ui.text_edit_singleline(&mut it.name);
        ui.color_edit_button_rgb(&mut it.color);
    });
    ui.label("Description");
    ui.add(egui::TextEdit::multiline(&mut it.description).desired_rows(2).desired_width(f32::INFINITY));
    let mut has = story.start_items.contains(&it.name);
    if ui.checkbox(&mut has, "Player starts with this item").changed() {
        if has { story.start_items.push(it.name.clone()); } else { story.start_items.retain(|x| *x != it.name); }
    }
}

fn cutscenes(ui: &mut egui::Ui, story: &mut Story, st: &mut StoryUi, n: &Names) {
    list_ui(ui, &mut story.cutscenes, &mut st.cut, |c| c.name.clone(),
        |i| Cutscene { name: format!("Cutscene {}", i + 1), ..Default::default() }, "Cutscene");
    let Some(c) = story.cutscenes.get_mut(st.cut) else { ui.label("No cutscenes yet."); return; };
    ui.horizontal(|ui| {
        ui.label("Name");
        ui.text_edit_singleline(&mut c.name);
        if ui.button("Sort by time").clicked() {
            c.steps.sort_by(|a, b| a.at.partial_cmp(&b.at).unwrap_or(std::cmp::Ordering::Equal));
        }
    });
    // Timeline
    let len = c.length().max(1.0);
    let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 30.0), Sense::hover());
    let p = ui.painter_at(rect);
    p.rect_filled(rect, 4.0, Color32::from_gray(30));
    for s in 0..=(len.ceil() as i32) {
        let x = rect.left() + rect.width() * (s as f32 / len);
        p.line_segment([Pos2::new(x, rect.bottom() - 6.0), Pos2::new(x, rect.bottom())], Stroke::new(1.0_f32, Color32::GRAY));
    }
    for (i, s) in c.steps.iter().enumerate() {
        let x = rect.left() + rect.width() * (s.at / len);
        p.circle_filled(Pos2::new(x, rect.center().y - 3.0), 5.0, Color32::from_rgb(255, 190, 60));
        p.text(Pos2::new(x + 6.0, rect.top() + 2.0), egui::Align2::LEFT_TOP, format!("{i}"),
            egui::FontId::proportional(10.0), Color32::WHITE);
    }
    ui.label(RichText::new(format!("Length: {len:.1} s")).small().weak());
    let mut rm = None;
    for (i, s) in c.steps.iter_mut().enumerate() {
        ui.push_id(("step", i), |ui| {
            ui.horizontal_wrapped(|ui| {
                if ui.small_button("x").clicked() { rm = Some(i); }
                ui.label(format!("{i}"));
                ui.add(egui::DragValue::new(&mut s.at).speed(0.05).range(0.0..=600.0).prefix("at ").suffix(" s"));
                action_ui(ui, &mut s.action, n);
            });
        });
    }
    if let Some(i) = rm { c.steps.remove(i); }
    if ui.small_button("+ Step").clicked() {
        let at = c.steps.iter().map(|s| s.at).fold(0.0, f32::max) + 1.0;
        c.steps.push(Step { at, action: Action::make(1) });
    }
}

fn triggers(ui: &mut egui::Ui, story: &mut Story, st: &mut StoryUi, n: &Names) {
    list_ui(ui, &mut story.triggers, &mut st.trig, |t| t.name.clone(),
        |i| Trigger { name: format!("Trigger {}", i + 1), once: true, ..Default::default() }, "Trigger");
    let Some(t) = story.triggers.get_mut(st.trig) else { ui.label("No triggers yet."); return; };
    ui.horizontal(|ui| { ui.label("Name"); ui.text_edit_singleline(&mut t.name); });
    ui.horizontal_wrapped(|ui| {
        ui.label("When");
        let mut k = t.when.kind();
        egui::ComboBox::from_id_source("when").selected_text(When::KINDS[k]).show_ui(ui, |ui| {
            for (i, name) in When::KINDS.iter().enumerate() { ui.selectable_value(&mut k, i, *name); }
        });
        if k != t.when.kind() { t.when = When::make(k); }
        match &mut t.when {
            When::Start => {}
            When::Interact { object } | When::Enter { object } => pick(ui, object, &n.objects, "object"),
            When::FlagSet { flag } => pick(ui, flag, &n.flags, "flag"),
        }
    });
    cond_ui(ui, &mut t.cond, n);
    ui.checkbox(&mut t.once, "Only once");
    actions_ui(ui, &mut t.actions, n, "Then do");
}

fn bezier(p: &egui::Painter, a: Pos2, b: Pos2, c: Color32) {
    let dx = ((b.x - a.x).abs() * 0.5).max(40.0);
    let pts = [a, a + Vec2::new(dx, 0.0), b - Vec2::new(dx, 0.0), b];
    p.add(egui::epaint::CubicBezierShape::from_points_stroke(pts, false, Color32::TRANSPARENT, Stroke::new(2.0_f32, c)));
    p.circle_filled(b, 4.0, c);
}

const NODE_W: f32 = 220.0;

fn choice_y(r: Rect, ci: usize) -> f32 { r.top() + 58.0 + 20.0 * ci as f32 }
fn choice_dot(r: Rect, ci: usize) -> Pos2 { Pos2::new(r.right(), choice_y(r, ci)) }

fn dialogues(ui: &mut egui::Ui, story: &mut Story, st: &mut StoryUi, n: &Names) {
    list_ui(ui, &mut story.dialogues, &mut st.dlg, |d| d.name.clone(),
        |i| Dialogue::new(&format!("Dialogue {}", i + 1)), "Dialogue");
    let Some(d) = story.dialogues.get_mut(st.dlg) else {
        ui.label("No dialogues yet. Press + Dialogue.");
        return;
    };
    ui.horizontal_wrapped(|ui| {
        ui.label("Name");
        ui.text_edit_singleline(&mut d.name);
        if ui.button("+ Node").clicked() {
            let k = (d.nodes.len() % 5) as f32;
            let pos = [-st.pan.x + 60.0 + 40.0 * k, -st.pan.y + 60.0 + 30.0 * k];
            let id = d.add_node("Someone", "...", pos);
            st.node = Some(id);
        }
        ui.label(RichText::new("Drag a node's header to move it. Drag from a choice dot onto a node to link. Drag empty space to pan.").small().weak());
    });
    ui.horizontal_top(|ui| { ui.vertical(|ui| { ui.set_width((ui.available_width() - 340.0).max(300.0)); canvas(ui, d, st); }); ui.vertical(|ui| { ui.set_width(330.0); egui::ScrollArea::vertical().id_source("node_insp").max_height(380.0).show(ui, |ui| node_inspector(ui, d, st, n)); }); });
}

fn canvas(ui: &mut egui::Ui, d: &mut Dialogue, st: &mut StoryUi) {
    let size = egui::vec2(ui.available_width(), 380.0);
    let (rect, bg) = ui.allocate_exact_size(size, Sense::click_and_drag());
    if bg.dragged() && st.link.is_none() { st.pan += bg.drag_delta(); }
    if bg.clicked() { st.node = None; }
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 6.0, Color32::from_gray(24));
    let step = 32.0;
    let grid = Stroke::new(1.0_f32, Color32::from_gray(34));
    let mut x = rect.left() + st.pan.x.rem_euclid(step);
    while x < rect.right() {
        painter.line_segment([Pos2::new(x, rect.top()), Pos2::new(x, rect.bottom())], grid);
        x += step;
    }
    let mut y = rect.top() + st.pan.y.rem_euclid(step);
    while y < rect.bottom() {
        painter.line_segment([Pos2::new(rect.left(), y), Pos2::new(rect.right(), y)], grid);
        y += step;
    }

    let origin = rect.min + st.pan;
    let node_rect = |nd: &DNode| {
        let h = 58.0 + 20.0 * nd.choices.len().max(1) as f32;
        Rect::from_min_size(origin + Vec2::new(nd.pos[0], nd.pos[1]), Vec2::new(NODE_W, h))
    };
    let rects: Vec<(usize, Rect)> = d.nodes.iter().map(|nd| (nd.id, node_rect(nd))).collect();
    let find = |id: usize| rects.iter().find(|(i, _)| *i == id).map(|(_, r)| *r);

    // Links
    for nd in &d.nodes {
        let r = node_rect(nd);
        for (ci, c) in nd.choices.iter().enumerate() {
            if let Some(t) = c.next.and_then(|t| find(t)) {
                bezier(&painter, choice_dot(r, ci), Pos2::new(t.left(), t.top() + 11.0), Color32::from_rgb(120, 170, 255));
            }
        }
    }

    // Nodes
    let mut moved: Option<(usize, Vec2)> = None;
    let mut clicked = None;
    let mut link_start = None;
    let font = |s: f32| egui::FontId::proportional(s);
    for nd in &d.nodes {
        let r = node_rect(nd);
        let selected = st.node == Some(nd.id);
        let start = d.start == nd.id;
        painter.rect_filled(r, 6.0, Color32::from_gray(if selected { 60 } else { 44 }));
        let border = if start { Color32::from_rgb(90, 200, 110) }
            else if selected { Color32::from_rgb(255, 200, 80) } else { Color32::from_gray(85) };
        painter.rect_stroke(r, 6.0, Stroke::new(1.5_f32, border));
        let header = Rect::from_min_size(r.min, Vec2::new(NODE_W, 22.0));
        painter.rect_filled(header, 6.0, Color32::from_gray(if selected { 75 } else { 58 }));
        let title = format!("#{} {}{}", nd.id, nd.speaker, if start { "  (start)" } else { "" });
        painter.text(header.left_center() + Vec2::new(8.0, 0.0), egui::Align2::LEFT_CENTER, title, font(13.0), Color32::WHITE);
        let body: String = nd.text.chars().take(34).collect();
        painter.text(r.min + Vec2::new(8.0, 36.0), egui::Align2::LEFT_CENTER, body, font(12.0), Color32::from_gray(205));
        if nd.choices.is_empty() {
            painter.text(Pos2::new(r.left() + 8.0, choice_y(r, 0)), egui::Align2::LEFT_CENTER,
                "(no choices: click to close)", font(11.0), Color32::from_gray(140));
        }
        let id = ui.id().with(("node", nd.id));
        let hr = ui.interact(header, id, Sense::click_and_drag());
        if hr.dragged() { moved = Some((nd.id, hr.drag_delta())); }
        if hr.clicked() || hr.drag_started() { clicked = Some(nd.id); }
        let body_rect = Rect::from_min_max(Pos2::new(r.left(), header.bottom()), r.max);
        if ui.interact(body_rect, id.with("body"), Sense::click()).clicked() { clicked = Some(nd.id); }
        for (ci, c) in nd.choices.iter().enumerate() {
            let cy = choice_y(r, ci);
            let txt: String = c.text.chars().take(28).collect();
            painter.text(Pos2::new(r.left() + 12.0, cy), egui::Align2::LEFT_CENTER, format!("> {txt}"), font(12.0), Color32::from_rgb(190, 210, 255));
            let dot = choice_dot(r, ci);
            let dr = ui.interact(Rect::from_center_size(dot, Vec2::splat(14.0)), id.with(("dot", ci)), Sense::drag());
            let col = if c.next.is_some() { Color32::from_rgb(120, 170, 255) } else { Color32::from_gray(150) };
            painter.circle_filled(dot, if dr.hovered() { 7.0 } else { 5.0 }, col);
            if dr.drag_started() { link_start = Some((nd.id, ci)); }
        }
    }
    if let Some(id) = clicked { st.node = Some(id); }
    if let Some((id, dv)) = moved {
        if let Some(nd) = d.nodes.iter_mut().find(|x| x.id == id) {
            nd.pos[0] += dv.x;
            nd.pos[1] += dv.y;
        }
    }
    if let Some(l) = link_start { st.link = Some(l); }
    if let Some((nid, ci)) = st.link {
        let pointer = ui.input(|i| i.pointer.interact_pos());
        let down = ui.input(|i| i.pointer.primary_down());
        if let (Some(p), Some(r)) = (pointer, find(nid)) {
            bezier(&painter, choice_dot(r, ci), p, Color32::from_rgb(255, 220, 60));
        }
        if !down {
            let target = pointer.and_then(|p| rects.iter().find(|(_, r)| r.contains(p)).map(|(i, _)| *i));
            if let Some(nd) = d.nodes.iter_mut().find(|x| x.id == nid) {
                if let Some(c) = nd.choices.get_mut(ci) { c.next = target; }
            }
            st.link = None;
        }
    }
}

fn node_inspector(ui: &mut egui::Ui, d: &mut Dialogue, st: &mut StoryUi, n: &Names) {
    let Some(id) = st.node else { ui.label("Click a node to edit it."); return; };
    let labels: Vec<(usize, String)> = d.nodes.iter().map(|x| (x.id, format!("#{} {}", x.id, x.speaker))).collect();
    let start = d.start;
    let (mut make_start, mut delete) = (false, false);
    let Some(nd) = d.nodes.iter_mut().find(|x| x.id == id) else { st.node = None; return; };
    ui.separator();
    ui.horizontal(|ui| {
        ui.strong(format!("Node #{id}"));
        if start != id && ui.button("Make start").clicked() { make_start = true; }
        if ui.button("Delete node").clicked() { delete = true; }
    });
    ui.horizontal_wrapped(|ui| { ui.label("Speaker"); pick(ui, &mut nd.speaker, &n.objects, "name"); });
    ui.label("Text");
    ui.add(egui::TextEdit::multiline(&mut nd.text).desired_rows(3).desired_width(f32::INFINITY));
    ui.push_id("node_actions", |ui| actions_ui(ui, &mut nd.actions, n, "When this line is shown"));
    ui.label(RichText::new("Choices (no choices = click to close)").strong());
    let mut rm = None;
    for (ci, c) in nd.choices.iter_mut().enumerate() {
        ui.push_id(("choice", ci), |ui| {
            egui::Frame::group(ui.style()).show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    if ui.small_button("x").clicked() { rm = Some(ci); }
                    ui.add(egui::TextEdit::singleline(&mut c.text).hint_text("Choice text").desired_width(200.0));
                    let cur = c.next.and_then(|t| labels.iter().find(|(i, _)| *i == t))
                        .map(|(_, l)| l.clone()).unwrap_or_else(|| "End".into());
                    egui::ComboBox::from_id_source("next").selected_text(format!("goes to {cur}")).show_ui(ui, |ui| {
                        ui.selectable_value(&mut c.next, None, "End");
                        for (i, l) in &labels { ui.selectable_value(&mut c.next, Some(*i), l.as_str()); }
                    });
                });
                cond_ui(ui, &mut c.cond, n);
                actions_ui(ui, &mut c.actions, n, "When picked");
            });
        });
    }
    if let Some(i) = rm { nd.choices.remove(i); }
    if ui.button("+ Choice").clicked() {
        nd.choices.push(Choice { text: "Okay".into(), ..Default::default() });
    }
    if make_start { d.start = id; }
    if delete {
        d.nodes.retain(|x| x.id != id);
        for x in d.nodes.iter_mut() {
            for c in x.choices.iter_mut() {
                if c.next == Some(id) { c.next = None; }
            }
        }
        st.node = None;
    }
}
