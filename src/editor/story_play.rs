// Runs the Story in Play mode: triggers, dialogue, quests, inventory, cutscenes, fades
use crate::camera::Camera;
use crate::math::Vec3;
use crate::scene::Scene;
use crate::story::*;
use eframe::egui::{self, Color32, Key, RichText};
use std::collections::HashMap;

struct Tween { obj: usize, from: Vec3, by: Vec3, t: f32, dur: f32 }
struct CamTween { from: (Vec3, f32, f32), to: (Vec3, f32, f32), t: f32, dur: f32 }
struct QuestState { name: String, done: Vec<bool>, complete: bool }

const NUM_KEYS: [Key; 9] = [
    Key::Num1, Key::Num2, Key::Num3, Key::Num4, Key::Num5, Key::Num6, Key::Num7, Key::Num8, Key::Num9,
];

fn smooth(k: f32) -> f32 { k * k * (3.0 - 2.0 * k) }

pub struct StoryPlayer {
    flags: HashMap<String, bool>,
    inv: Vec<String>,
    quests: Vec<QuestState>,
    dialogue: Option<(usize, usize)>,
    cuts: Vec<(usize, f32, usize)>,
    tweens: Vec<Tween>,
    cam: Option<CamTween>,
    fade: f32,
    fade_tw: Option<(f32, f32, f32, f32)>,
    fired: Vec<bool>,
    inside: Vec<bool>,
    flag_was: Vec<bool>,
    toasts: Vec<(String, f32)>,
    show_inv: bool,
    started: bool,
    pending: Vec<Action>,
}

impl StoryPlayer {
    pub fn new(story: &Story) -> Self {
        Self {
            flags: HashMap::new(), inv: story.start_items.clone(), quests: vec![],
            dialogue: None, cuts: vec![], tweens: vec![], cam: None,
            fade: 0.0, fade_tw: None, fired: vec![], inside: vec![], flag_was: vec![],
            toasts: vec![], show_inv: false, started: false, pending: vec![],
        }
    }

    fn ok(&self, c: &Cond) -> bool {
        let flag_ok = c.flag.is_empty() || self.flags.get(&c.flag).copied().unwrap_or(false) == c.flag_is;
        let item_ok = c.item.is_empty() || self.inv.contains(&c.item);
        flag_ok && item_ok
    }

    fn toast(&mut self, s: impl Into<String>) { self.toasts.push((s.into(), 3.0)); }

    fn find_obj(scene: &Scene, name: &str) -> Option<usize> {
        scene.objects.iter().position(|o| o.name == name)
    }

    fn enter_node(&mut self, story: &Story, di: usize, id: usize) {
        self.dialogue = Some((di, id));
        if let Some(nd) = story.dialogues.get(di).and_then(|d| d.node(id)) {
            self.pending.extend(nd.actions.iter().cloned());
        }
    }

    fn run(&mut self, story: &Story, scene: &mut Scene, cam: &Camera, a: &Action) {
        match a {
            Action::Nothing => {}
            Action::Message { text } => self.toast(text.clone()),
            Action::SetFlag { flag, value } => { self.flags.insert(flag.clone(), *value); }
            Action::GiveItem { item } => {
                if !self.inv.contains(item) { self.inv.push(item.clone()); }
                self.toast(format!("Got {item}"));
            }
            Action::TakeItem { item } => self.inv.retain(|x| x != item),
            Action::StartQuest { quest } => {
                let known = self.quests.iter().any(|s| s.name == *quest);
                if let (false, Some(q)) = (known, story.quests.iter().find(|q| q.name == *quest)) {
                    self.quests.push(QuestState { name: quest.clone(), done: vec![false; q.objectives.len()], complete: false });
                    self.toast(format!("New quest: {quest}"));
                }
            }
            Action::CompleteObjective { quest, objective } => {
                let mut msg = None;
                if let Some(s) = self.quests.iter_mut().find(|s| s.name == *quest) {
                    if let Some(d) = s.done.get_mut(*objective) { *d = true; }
                    if !s.complete && s.done.iter().all(|d| *d) {
                        s.complete = true;
                        msg = Some(format!("Quest complete: {quest}"));
                    }
                }
                if let Some(m) = msg { self.toast(m); }
            }
            Action::StartDialogue { name } => {
                if let Some(di) = story.dialogues.iter().position(|d| d.name == *name) {
                    let start = story.dialogues[di].start;
                    self.enter_node(story, di, start);
                }
            }
            Action::PlayCutscene { name } => {
                if let Some(ci) = story.cutscenes.iter().position(|c| c.name == *name) { self.cuts.push((ci, 0.0, 0)); }
            }
            Action::Show { object } => {
                for o in scene.objects.iter_mut().filter(|o| o.name == *object) { o.active = true; }
            }
            Action::Hide { object } => {
                for o in scene.objects.iter_mut().filter(|o| o.name == *object) { o.active = false; }
            }
            Action::MoveBy { object, by, secs } => {
                if let Some(i) = Self::find_obj(scene, object) {
                    let by = Vec3::new(by[0], by[1], by[2]);
                    let from = scene.objects[i].shape.position();
                    if *secs <= 0.0 { scene.objects[i].shape.set_position(from + by); }
                    else { self.tweens.push(Tween { obj: i, from, by, t: 0.0, dur: *secs }); }
                }
            }
            Action::CameraTo { pos, yaw, pitch, secs } => {
                self.cam = Some(CamTween {
                    from: (cam.position, cam.yaw, cam.pitch),
                    to: (Vec3::new(pos[0], pos[1], pos[2]), *yaw, *pitch),
                    t: 0.0, dur: secs.max(0.001),
                });
            }
            Action::Fade { to, secs } => { self.fade_tw = Some((self.fade, *to, 0.0, secs.max(0.001))); }
        }
    }

    fn flush(&mut self, story: &Story, scene: &mut Scene, cam: &Camera) {
        let mut guard = 0;
        while !self.pending.is_empty() && guard < 200 {
            let a = self.pending.remove(0);
            self.run(story, scene, cam, &a);
            guard += 1;
        }
    }

    pub fn frame(&mut self, ctx: &egui::Context, story: &Story, scene: &mut Scene, cam: &mut Camera, dt: f32) {
        let typing = ctx.wants_keyboard_input();
        let key = |k: Key| !typing && ctx.input(|i| i.key_pressed(k));
        let dialogue_was_open = self.dialogue.is_some();
        let n = story.triggers.len();
        self.fired.resize(n, false);
        self.inside.resize(n, false);
        self.flag_was.resize(n, false);

        // What the player is looking at (within reach)
        let ray = cam.ray_for_pixel(50, 50, 101, 101);
        let look = scene.pick(&ray).filter(|&i| scene.objects[i].intersect(&ray, 0.001, 3.5).is_some());
        let look_name = look.map(|i| scene.objects[i].name.clone());
        let pressed_e = key(Key::E) && !dialogue_was_open;
        if key(Key::I) { self.show_inv = !self.show_inv; }

        // Triggers
        let mut hint = None;
        for (ti, t) in story.triggers.iter().enumerate() {
            if t.once && self.fired[ti] { continue; }
            let fire = match &t.when {
                When::Start => !self.started,
                When::Interact { object } => {
                    let here = look_name.as_deref() == Some(object.as_str());
                    if here && self.ok(&t.cond) { hint = Some(object.clone()); }
                    here && pressed_e
                }
                When::Enter { object } => {
                    let p = cam.position;
                    let inside = Self::find_obj(scene, object)
                        .and_then(|i| scene.objects[i].shape.bounds())
                        .map(|(a, b)| p.x >= a.x && p.x <= b.x && p.z >= a.z && p.z <= b.z && p.y - 1.5 <= b.y && p.y >= a.y)
                        .unwrap_or(false);
                    let was = self.inside[ti];
                    self.inside[ti] = inside;
                    inside && !was
                }
                When::FlagSet { flag } => {
                    let now = self.flags.get(flag).copied().unwrap_or(false);
                    let was = self.flag_was[ti];
                    self.flag_was[ti] = now;
                    now && !was
                }
            };
            if fire && self.ok(&t.cond) {
                self.fired[ti] = true;
                self.pending.extend(t.actions.iter().cloned());
            }
        }
        self.started = true;

        // Cutscenes
        let mut cuts = std::mem::take(&mut self.cuts);
        let mut queued = Vec::new();
        cuts.retain_mut(|(ci, t, next)| {
            let Some(c) = story.cutscenes.get(*ci) else { return false };
            *t += dt;
            let mut steps: Vec<&Step> = c.steps.iter().collect();
            steps.sort_by(|a, b| a.at.partial_cmp(&b.at).unwrap_or(std::cmp::Ordering::Equal));
            while *next < steps.len() && steps[*next].at <= *t {
                queued.push(steps[*next].action.clone());
                *next += 1;
            }
            *next < steps.len() || *t < c.length()
        });
        self.cuts = cuts;
        self.pending.extend(queued);
        self.flush(story, scene, cam);

        // Animations
        self.tweens.retain_mut(|tw| {
            tw.t += dt;
            let k = (tw.t / tw.dur).min(1.0);
            if let Some(o) = scene.objects.get_mut(tw.obj) { o.shape.set_position(tw.from + tw.by * smooth(k)); }
            k < 1.0
        });
        let mut cam_done = false;
        if let Some(ct) = &mut self.cam {
            ct.t += dt;
            let k = (ct.t / ct.dur).min(1.0);
            let e = smooth(k);
            cam.position = ct.from.0 + (ct.to.0 - ct.from.0) * e;
            cam.yaw = ct.from.1 + (ct.to.1 - ct.from.1) * e;
            cam.pitch = ct.from.2 + (ct.to.2 - ct.from.2) * e;
            cam_done = k >= 1.0;
        }
        if cam_done { self.cam = None; }
        let mut fade_done = false;
        if let Some((from, to, t, dur)) = &mut self.fade_tw {
            *t += dt;
            let k = (*t / *dur).min(1.0);
            self.fade = *from + (*to - *from) * k;
            fade_done = k >= 1.0;
        }
        if fade_done { self.fade_tw = None; }
        for t in self.toasts.iter_mut() { t.1 -= dt; }
        self.toasts.retain(|t| t.1 > 0.0);

        self.draw(ctx, story, &key, dialogue_was_open, hint);
        self.flush(story, scene, cam);
    }

    fn draw(&mut self, ctx: &egui::Context, story: &Story, key: &dyn Fn(Key) -> bool, was_open: bool, hint: Option<String>) {
        if self.fade > 0.001 {
            let a = (self.fade.clamp(0.0, 1.0) * 255.0) as u8;
            ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::new("story_fade")))
                .rect_filled(ctx.screen_rect(), 0.0, Color32::from_black_alpha(a));
        }

        // Dialogue
        if let Some((di, id)) = self.dialogue {
            match story.dialogues.get(di).and_then(|d| d.node(id)).cloned() {
                None => self.dialogue = None,
                Some(nd) => {
                    let visible: Vec<(usize, Choice)> = nd.choices.iter().cloned().enumerate()
                        .filter(|(_, c)| self.ok(&c.cond)).collect();
                    let (mut picked, mut close) = (None, false);
                    egui::Area::new(egui::Id::new("story_dialogue"))
                        .order(egui::Order::Foreground)
                        .anchor(egui::Align2::CENTER_BOTTOM, [0.0, -30.0])
                        .show(ctx, |ui| {
                            egui::Frame::popup(ui.style()).inner_margin(14.0).show(ui, |ui| {
                                ui.set_width(520.0);
                                if !nd.speaker.is_empty() {
                                    ui.label(RichText::new(&nd.speaker).strong().size(16.0).color(Color32::from_rgb(255, 210, 120)));
                                }
                                ui.label(RichText::new(&nd.text).size(15.0));
                                ui.add_space(6.0);
                                if visible.is_empty() && ui.button("Continue (E)").clicked() { close = true; }
                                for (n, (ci, c)) in visible.iter().enumerate() {
                                    if ui.button(format!("{}. {}", n + 1, c.text)).clicked() { picked = Some(*ci); }
                                }
                            });
                        });
                    if was_open {
                        if visible.is_empty() && (key(Key::E) || key(Key::Space)) { close = true; }
                        for (n, (ci, _)) in visible.iter().enumerate().take(9) {
                            if key(NUM_KEYS[n]) { picked = Some(*ci); }
                        }
                    }
                    if let Some(ci) = picked {
                        let c = nd.choices[ci].clone();
                        self.pending.extend(c.actions.iter().cloned());
                        match c.next {
                            Some(next) => self.enter_node(story, di, next),
                            None => self.dialogue = None,
                        }
                    }
                    if close { self.dialogue = None; }
                }
            }
        } else if let Some(h) = hint {
            egui::Area::new(egui::Id::new("story_hint"))
                .anchor(egui::Align2::CENTER_BOTTOM, [0.0, -60.0])
                .show(ctx, |ui| {
                    egui::Frame::popup(ui.style()).show(ui, |ui| { ui.label(RichText::new(format!("E: {h}")).strong()); });
                });
        }

        // Quests
        if !self.quests.is_empty() {
            egui::Area::new(egui::Id::new("story_quests"))
                .anchor(egui::Align2::RIGHT_TOP, [-14.0, 90.0])
                .show(ctx, |ui| {
                    egui::Frame::popup(ui.style()).show(ui, |ui| {
                        for q in &self.quests {
                            let title = if q.complete { format!("{} (done)", q.name) } else { q.name.clone() };
                            ui.label(RichText::new(title).strong());
                            if let Some(def) = story.quests.iter().find(|d| d.name == q.name) {
                                for (i, o) in def.objectives.iter().enumerate() {
                                    let mark = if q.done.get(i).copied().unwrap_or(false) { "[x]" } else { "[ ]" };
                                    ui.label(format!("{mark} {o}"));
                                }
                            }
                            ui.add_space(4.0);
                        }
                    });
                });
        }

        // Inventory
        egui::Area::new(egui::Id::new("story_inv"))
            .anchor(egui::Align2::LEFT_BOTTOM, [14.0, -14.0])
            .show(ctx, |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    if self.show_inv {
                        ui.label(RichText::new("Inventory (I)").strong());
                        if self.inv.is_empty() { ui.label("Empty"); }
                        for name in &self.inv {
                            ui.horizontal(|ui| {
                                let c = story.items.iter().find(|i| i.name == *name).map(|i| i.color).unwrap_or([0.8; 3]);
                                let col = Color32::from_rgb((c[0] * 255.0) as u8, (c[1] * 255.0) as u8, (c[2] * 255.0) as u8);
                                let (r, _) = ui.allocate_exact_size(egui::vec2(12.0, 12.0), egui::Sense::hover());
                                ui.painter().rect_filled(r, 2.0, col);
                                ui.label(name);
                            });
                        }
                    } else {
                        ui.label(format!("I: inventory ({})", self.inv.len()));
                    }
                });
            });

        // Messages
        if !self.toasts.is_empty() {
            egui::Area::new(egui::Id::new("story_toasts"))
                .anchor(egui::Align2::CENTER_TOP, [0.0, 80.0])
                .show(ctx, |ui| {
                    for (t, _) in &self.toasts {
                        egui::Frame::popup(ui.style()).show(ui, |ui| { ui.label(RichText::new(t).size(15.0)); });
                    }
                });
        }
    }
}

impl StoryPlayer {
    pub fn wants_cursor(&self) -> bool { self.dialogue.is_some() }
}
