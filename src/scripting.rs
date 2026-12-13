//! In-app scripting with Rhai (Rust-like syntax). Text scripts and node graphs both run here.
use crate::camera::Camera;
use crate::math::{Ray, Vec3};
use crate::scene::{Object, Scene, Shape};
use eframe::egui;
use rhai::{CallFnOptions, Dynamic, Engine, Scope, AST};
use serde::{Deserialize, Serialize};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

/// How far away you can interact with things (metres)
pub const REACH: f32 = 3.0;
const EYE: f32 = 1.5;

#[derive(Clone, Serialize, Deserialize)]
pub enum ScriptKind { Text(String), Graph(crate::nodes::Graph) }

#[derive(Clone, Serialize, Deserialize)]
pub struct Script { pub name: String, pub enabled: bool, pub kind: ScriptKind }

impl Script {
    pub fn text(name: &str, src: &str) -> Self {
        Self { name: name.into(), enabled: true, kind: ScriptKind::Text(src.into()) }
    }
    pub fn source(&self) -> String {
        match &self.kind {
            ScriptKind::Text(s) => s.clone(),
            ScriptKind::Graph(g) => crate::nodes::compile(g),
        }
    }
}

pub const EXAMPLE: &str = r#"// Runs once when you press Play
fn on_start() {
    print("Game started!");
    set("spawned", 0.0);
}

// Runs every frame. dt = seconds since the last frame
fn on_update(dt) {
    if exists("Mirror") {
        set_pos("Mirror", 2.5, 1.2 + sin(time() * 2.0) * 0.5, -6.0);
    }
    set("cooldown", get("cooldown", 0.0) - dt);
    if key("R") && get("cooldown", 0.0) <= 0.0 {
        let n = get("spawned", 0.0) + 1.0;
        set("spawned", n);
        let name = "Ball " + n;
        spawn_sphere(name, player_x(), player_y() + 1.0, player_z() - 4.0, 0.4);
        set_color(name, rand(), rand(), rand());
        set_glow(name, 0.3);
        set("cooldown", 0.25);
    }
    if looking_at() != "" { show_text("Looking at: " + looking_at()); }
}

// Runs when you look at something within reach and press E
fn on_interact(name) {
    message("You poked " + name);
}
"#;

struct Tween { name: String, from: Vec3, to: Vec3, t: f32, dur: f32 }

/// Everything scripts can see and change while they run
pub struct World {
    pub scene: Scene,
    pub cam: Camera,
    pub time: f32,
    pub keys: HashSet<String>,
    pub pressed: HashSet<String>,
    pub looking: String,
    pub vars: HashMap<String, Dynamic>,
    pub log: Vec<String>,
    hint: String,
    message: Option<(String, f32)>,
    tweens: Vec<Tween>,
    teleport: Option<Vec3>,
    rng: u32,
}

fn n(d: Dynamic) -> f32 {
    if let Ok(f) = d.as_float() { f as f32 } else if let Ok(i) = d.as_int() { i as f32 } else { 0.0 }
}

fn find<'a>(s: &'a mut Scene, name: &str) -> Option<&'a mut Object> {
    s.objects.iter_mut().find(|o| o.active && o.name == name)
}

fn pos_of(w: &World, name: &str) -> Option<Vec3> {
    w.scene.objects.iter().find(|o| o.active && o.name == name).map(|o| o.shape.position())
}

fn smooth(t: f32) -> f32 { let t = t.clamp(0.0, 1.0); t * t * (3.0 - 2.0 * t) }

fn register_api(e: &mut Engine, world: &Rc<RefCell<World>>) {
    macro_rules! reg { ($name:expr, $f:expr) => {{ e.register_fn($name, $f); }}; }

    let w = world.clone();
    e.on_print(move |s| w.borrow_mut().log.push(s.to_string()));

    // ---- input ----
    let w = world.clone(); reg!("key", move |k: &str| w.borrow().keys.contains(&k.to_lowercase()));
    let w = world.clone(); reg!("key_pressed", move |k: &str| w.borrow().pressed.contains(&k.to_lowercase()));
    let w = world.clone(); reg!("looking_at", move || -> String { w.borrow().looking.clone() });
    let w = world.clone(); reg!("time", move || w.borrow().time as f64);

    // ---- objects ----
    let w = world.clone(); reg!("exists", move |name: &str| pos_of(&w.borrow(), name).is_some());
    for (fname, axis) in [("get_x", 0usize), ("get_y", 1), ("get_z", 2)] {
        let w = world.clone();
        reg!(fname, move |name: &str| -> f64 {
            pos_of(&w.borrow(), name).map(|p| [p.x, p.y, p.z][axis] as f64).unwrap_or(0.0)
        });
    }
    let w = world.clone();
    reg!("set_pos", move |name: &str, x: Dynamic, y: Dynamic, z: Dynamic| {
        if let Some(o) = find(&mut w.borrow_mut().scene, name) { o.shape.set_position(Vec3::new(n(x), n(y), n(z))); }
    });
    let w = world.clone();
    reg!("move_by", move |name: &str, x: Dynamic, y: Dynamic, z: Dynamic| {
        if let Some(o) = find(&mut w.borrow_mut().scene, name) {
            let p = o.shape.position();
            o.shape.set_position(p + Vec3::new(n(x), n(y), n(z)));
        }
    });
    let w = world.clone();
    reg!("move_to", move |name: &str, x: Dynamic, y: Dynamic, z: Dynamic, secs: Dynamic| {
        let mut w = w.borrow_mut();
        if let Some(from) = pos_of(&w, name) {
            w.tweens.retain(|t| t.name != name);
            w.tweens.push(Tween { name: name.into(), from, to: Vec3::new(n(x), n(y), n(z)), t: 0.0, dur: n(secs).max(0.01) });
        }
    });
    let w = world.clone(); reg!("is_moving", move |name: &str| w.borrow().tweens.iter().any(|t| t.name == name));
    let w = world.clone();
    reg!("set_size", move |name: &str, x: Dynamic, y: Dynamic, z: Dynamic| {
        if let Some(o) = find(&mut w.borrow_mut().scene, name) {
            if let Shape::Cuboid { size, .. } = &mut o.shape { *size = Vec3::new(n(x.clone()), n(y), n(z)); }
            if let Shape::Sphere { radius, .. } = &mut o.shape { *radius = n(x); }
        }
    });
    let w = world.clone();
    reg!("set_color", move |name: &str, r: Dynamic, g: Dynamic, b: Dynamic| {
        if let Some(o) = find(&mut w.borrow_mut().scene, name) { o.material.color = Vec3::new(n(r), n(g), n(b)); }
    });
    let w = world.clone();
    reg!("set_glow", move |name: &str, a: Dynamic| {
        if let Some(o) = find(&mut w.borrow_mut().scene, name) { o.material.emissive = n(a); }
    });
    let w = world.clone();
    reg!("spawn_sphere", move |name: &str, x: Dynamic, y: Dynamic, z: Dynamic, r: Dynamic| {
        let o = Object::sphere(name, Vec3::new(n(x), n(y), n(z)), n(r).max(0.01), Vec3::new(0.8, 0.8, 0.8), 0.0);
        w.borrow_mut().scene.objects.push(o);
    });
    let w = world.clone();
    reg!("spawn_box", move |name: &str, x: Dynamic, y: Dynamic, z: Dynamic, sx: Dynamic, sy: Dynamic, sz: Dynamic| {
        let o = Object::cuboid(name, Vec3::new(n(x), n(y), n(z)), Vec3::new(n(sx), n(sy), n(sz)), Vec3::new(0.8, 0.8, 0.8));
        w.borrow_mut().scene.objects.push(o);
    });
    let w = world.clone();
    reg!("destroy", move |name: &str| { if let Some(o) = find(&mut w.borrow_mut().scene, name) { o.active = false; } });
    let w = world.clone();
    reg!("hide", move |name: &str| {
        for o in w.borrow_mut().scene.objects.iter_mut().filter(|o| o.name == name) { o.active = false; }
    });
    let w = world.clone();
    reg!("show", move |name: &str| {
        for o in w.borrow_mut().scene.objects.iter_mut().filter(|o| o.name == name) { o.active = true; }
    });
    let w = world.clone();
    reg!("distance", move |a: &str, b: &str| -> f64 {
        let w = w.borrow();
        match (pos_of(&w, a), pos_of(&w, b)) { (Some(p), Some(q)) => (p - q).length() as f64, _ => -1.0 }
    });
    let w = world.clone();
    reg!("count", move |prefix: &str| -> i64 {
        w.borrow().scene.objects.iter().filter(|o| o.active && o.name.starts_with(prefix)).count() as i64
    });

    // ---- player ----
    for (fname, axis) in [("player_x", 0usize), ("player_y", 1), ("player_z", 2), ("cam_x", 0), ("cam_y", 1), ("cam_z", 2)] {
        let w = world.clone();
        reg!(fname, move || -> f64 {
            let p = w.borrow().cam.position;
            [p.x, p.y, p.z][axis] as f64
        });
    }
    let w = world.clone();
    reg!("distance_to_player", move |name: &str| -> f64 {
        let w = w.borrow();
        pos_of(&w, name).map(|p| (p - w.cam.position).length() as f64).unwrap_or(-1.0)
    });
    let w = world.clone();
    reg!("inside", move |name: &str| -> bool {
        let w = w.borrow();
        let body = w.cam.position - Vec3::new(0.0, EYE * 0.5, 0.0);
        w.scene.objects.iter().filter(|o| o.active && o.name == name).any(|o| match o.shape {
            Shape::Cuboid { center, size } => {
                let h = size * 0.5;
                (body.x - center.x).abs() <= h.x && (body.y - center.y).abs() <= h.y + EYE * 0.5 && (body.z - center.z).abs() <= h.z
            }
            Shape::Sphere { center, radius } => (body - center).length() <= radius,
            Shape::Plane { .. } => false,
        })
    });
    let w = world.clone();
    reg!("teleport", move |x: Dynamic, y: Dynamic, z: Dynamic| {
        w.borrow_mut().teleport = Some(Vec3::new(n(x), n(y) + EYE, n(z)));
    });

    // ---- screen text ----
    let w = world.clone(); reg!("show_text", move |s: &str| { w.borrow_mut().hint = s.to_string(); });
    let w = world.clone(); reg!("message", move |s: &str| { w.borrow_mut().message = Some((s.to_string(), 3.0)); });
    let w = world.clone();
    reg!("message", move |s: &str, secs: Dynamic| { w.borrow_mut().message = Some((s.to_string(), n(secs))); });

    // ---- state & misc ----
    let w = world.clone();
    reg!("get", move |name: &str, default: Dynamic| -> Dynamic { w.borrow().vars.get(name).cloned().unwrap_or(default) });
    let w = world.clone();
    reg!("set", move |name: &str, v: Dynamic| { w.borrow_mut().vars.insert(name.to_string(), v); });
    let w = world.clone();
    reg!("rand", move || -> f64 { crate::physics::rand(&mut w.borrow_mut().rng) as f64 });
    let w = world.clone();
    reg!("set_sun", move |angle: Dynamic| { w.borrow_mut().scene.env.sun_elevation = n(angle); });
}

struct Entry { name: String, ast: AST, update: bool, interact: bool }

pub struct Runtime {
    engine: Engine,
    scope: Scope<'static>,
    scripts: Vec<Entry>,
    world: Rc<RefCell<World>>,
    pub log: Vec<String>,
    pub errors: Vec<String>,
}

fn has_fn(ast: &AST, name: &str) -> bool { ast.iter_functions().any(|f| f.name == name) }

impl Runtime {
    pub fn start(scene: &mut Scene, cam: &mut Camera) -> Self {
        let world = Rc::new(RefCell::new(World {
            scene: Scene::default(), cam: cam.clone(), time: 0.0, keys: HashSet::new(), pressed: HashSet::new(),
            looking: String::new(), vars: HashMap::new(), log: Vec::new(), hint: String::new(), message: None,
            tweens: Vec::new(), teleport: None, rng: 0x9E37_79B9,
        }));
        let mut engine = Engine::new();
        engine.set_max_operations(5_000_000);
        register_api(&mut engine, &world);

        let mut rt = Runtime { engine, scope: Scope::new(), scripts: Vec::new(), world, log: Vec::new(), errors: Vec::new() };
        let sources: Vec<(String, String)> = scene.scripts.iter().filter(|s| s.enabled).map(|s| (s.name.clone(), s.source())).collect();
        for (name, src) in sources {
            match rt.engine.compile(&src) {
                Ok(ast) => {
                    let (update, interact) = (has_fn(&ast, "on_update"), has_fn(&ast, "on_interact"));
                    rt.scripts.push(Entry { name, ast, update, interact });
                }
                Err(e) => rt.errors.push(format!("{name}: {e}")),
            }
        }

        rt.enter(scene, cam);
        {
            let Runtime { engine, scope, scripts, errors, .. } = &mut rt;
            for s in scripts.iter() {
                if let Err(e) = engine.run_ast_with_scope(scope, &s.ast) { errors.push(format!("{}: {e}", s.name)); continue; }
                if has_fn(&s.ast, "on_start") {
                    let opts = CallFnOptions::new().eval_ast(false);
                    if let Err(e) = engine.call_fn_with_options::<Dynamic>(opts, scope, &s.ast, "on_start", ()) {
                        errors.push(format!("{}: {e}", s.name));
                    }
                }
            }
        }
        rt.leave(scene, cam);
        rt
    }

    pub fn update(&mut self, ctx: &egui::Context, scene: &mut Scene, cam: &mut Camera, dt: f32) {
        let (keys, pressed): (HashSet<String>, HashSet<String>) = ctx.input(|i| {
            let down = i.keys_down.iter().map(|k| k.name().to_lowercase()).collect();
            let pressed = i.events.iter().filter_map(|e| match e {
                egui::Event::Key { key, pressed: true, repeat: false, .. } => Some(key.name().to_lowercase()),
                _ => None,
            }).collect();
            (down, pressed)
        });
        let typing = ctx.wants_keyboard_input();
        let ray = Ray { origin: cam.position, dir: cam.forward() };
        let looking = scene.intersect(&ray, 1e-3, REACH).map(|h| scene.objects[h.index].name.clone()).unwrap_or_default();
        let interact = !typing && pressed.contains("e") && !looking.is_empty();
        {
            let mut w = self.world.borrow_mut();
            w.keys = if typing { HashSet::new() } else { keys };
            w.pressed = if typing { HashSet::new() } else { pressed };
            w.looking = looking.clone();
            w.time += dt;
            w.hint.clear();
            if let Some((_, t)) = &mut w.message { *t -= dt; }
            if w.message.as_ref().map(|m| m.1 <= 0.0).unwrap_or(false) { w.message = None; }
        }

        self.enter(scene, cam);
        {
            // Advance smooth moves
            let mut g = self.world.borrow_mut();
            let w = &mut *g;
            for tw in w.tweens.iter_mut() {
                tw.t += dt;
                let k = smooth(tw.t / tw.dur);
                let p = tw.from * (1.0 - k) + tw.to * k;
                if let Some(o) = w.scene.objects.iter_mut().find(|o| o.name == tw.name) { o.shape.set_position(p); }
            }
            w.tweens.retain(|t| t.t < t.dur);
        }
        {
            let Runtime { engine, scope, scripts, errors, .. } = self;
            for s in scripts.iter_mut() {
                if s.update {
                    let opts = CallFnOptions::new().eval_ast(false);
                    if let Err(e) = engine.call_fn_with_options::<Dynamic>(opts, scope, &s.ast, "on_update", (dt as f64,)) {
                        errors.push(format!("{}: {e}", s.name));
                        s.update = false;
                    }
                }
                if interact && s.interact {
                    let opts = CallFnOptions::new().eval_ast(false);
                    if let Err(e) = engine.call_fn_with_options::<Dynamic>(opts, scope, &s.ast, "on_interact", (looking.clone(),)) {
                        errors.push(format!("{}: {e}", s.name));
                        s.interact = false;
                    }
                }
            }
        }
        self.leave(scene, cam);
    }

    /// (hint at the bottom, big message in the middle)
    pub fn hud(&self) -> (String, Option<String>) {
        let w = self.world.borrow();
        (w.hint.clone(), w.message.as_ref().map(|m| m.0.clone()))
    }

    fn enter(&mut self, scene: &mut Scene, cam: &Camera) {
        let mut w = self.world.borrow_mut();
        std::mem::swap(&mut w.scene, scene);
        w.cam = cam.clone();
    }

    fn leave(&mut self, scene: &mut Scene, cam: &mut Camera) {
        let mut w = self.world.borrow_mut();
        std::mem::swap(&mut w.scene, scene);
        if let Some(p) = w.teleport.take() { cam.position = p; }
        self.log.append(&mut w.log);
        if self.log.len() > 300 { let cut = self.log.len() - 300; self.log.drain(..cut); }
    }
}
