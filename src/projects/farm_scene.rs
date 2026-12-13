// Cozy Farm built as a normal editor scene: objects + one Rhai script
use super::{Kind, Project, ROOT};
use crate::scene::Scene;
use serde_json::{json, Value};
use std::fs;
use std::path::Path;

pub const FOLDER: &str = "demo_cozy_farm_v2";

pub fn migrate() {
    let old = Path::new(ROOT).join("demo_cozy_farm");
    if old.join("project.json").exists() {
        let trash = Path::new(ROOT).join(".trash");
        let _ = fs::create_dir_all(&trash);
        let _ = fs::rename(&old, trash.join(format!("demo_cozy_farm_old_{}", super::now())));
    }
}

pub fn intro_for(p: &Project) -> &'static str {
    if p.dir.ends_with(FOLDER) || (p.kind == Kind::Scene && p.name.contains("Cozy Farm")) { FARM_INTRO } else if p.dir.ends_with(super::tutorial::FOLDER) { super::tutorial::INTRO } else { super::intro(p.kind) }
}

fn v3(a: [f32; 3]) -> Value { json!({"x": a[0], "y": a[1], "z": a[2]}) }

fn paint(o: &mut Value, col: [f32; 3], none_b: &Value) {
    if let Some(m) = o.get_mut("material") {
        m["color"] = v3(col);
        for k in ["reflectivity", "checker", "emissive"] {
            if let Some(f) = m.get_mut(k) {
                let new = match &*f { Value::Bool(_) => json!(false), Value::Object(_) => v3([0.0; 3]), _ => json!(0.0) };
                *f = new;
            }
        }
    }
    if o.get("behavior").is_some() { o["behavior"] = none_b.clone(); }
    if o.get("collectible").is_some() { o["collectible"] = json!(false); }
}

struct B { boxt: Value, sph: Value, none_b: Value, out: Vec<Value> }

impl B {
    fn cube(&mut self, name: &str, c: [f32; 3], s: [f32; 3], col: [f32; 3]) {
        let mut o = self.boxt.clone();
        o["name"] = json!(name);
        o["shape"] = json!({"Cuboid": {"center": v3(c), "size": v3(s)}});
        paint(&mut o, col, &self.none_b);
        self.out.push(o);
    }
    fn ball(&mut self, name: &str, c: [f32; 3], r: f32, col: [f32; 3]) {
        let mut o = self.sph.clone();
        o["name"] = json!(name);
        o["shape"] = json!({"Sphere": {"center": v3(c), "radius": r}});
        paint(&mut o, col, &self.none_b);
        self.out.push(o);
    }
}

pub fn build(dir: &Path) -> Scene {
    let base = Scene::demo();
    let _ = fs::write(dir.join("farm.rhai"), SCRIPT);
    let Ok(mut v) = serde_json::to_value(&base) else { return base; };
    let objs = v["objects"].as_array().cloned().unwrap_or_default();
    let pick = |k: &str| objs.iter().find(|o| o["shape"].get(k).is_some()).cloned();
    let (Some(boxt), Some(sph), Some(plane)) = (pick("Cuboid"), pick("Sphere"), pick("Plane")) else {
        eprintln!("farm demo: could not find template objects");
        return base;
    };
    let mut b = B { none_b: plane["behavior"].clone(), boxt, sph, out: vec![] };

    let mut ground = plane.clone();
    ground["name"] = json!("Grass");
    paint(&mut ground, [0.36, 0.62, 0.28], &b.none_b);
    b.out.push(ground);

    // Field: 4 rows x 4 columns. Names starting with ~ are not solid, so you can walk over them.
    for r in 0..4 {
        for c in 0..4 {
            let k = format!("{r}_{c}");
            let (x, z) = (-3.0 + c as f32 * 2.0, -4.0 - r as f32 * 2.0);
            b.cube(&format!("~Soil {k}"), [x, 0.1, z], [1.7, 0.2, 1.7], [0.45, 0.3, 0.18]);
            b.ball(&format!("~Crop {k}"), [x, 0.4, z], 0.12, [0.3, 0.8, 0.3]);
        }
    }
    let wood = [0.55, 0.38, 0.22];
    b.cube("Fence Back", [0.0, 0.5, -13.0], [12.0, 1.0, 0.15], wood);
    b.cube("Fence Left", [-6.0, 0.5, -7.0], [0.15, 1.0, 12.0], wood);
    b.cube("Fence Right", [6.0, 0.5, -7.0], [0.15, 1.0, 12.0], wood);
    b.cube("House", [-10.0, 1.5, -6.0], [4.0, 3.0, 4.0], [0.9, 0.82, 0.65]);
    b.cube("Roof", [-10.0, 3.25, -6.0], [4.6, 0.5, 4.6], [0.7, 0.2, 0.15]);
    b.cube("~Door", [-7.97, 0.9, -6.0], [0.06, 1.8, 1.0], [0.4, 0.25, 0.12]);
    b.cube("Seed Crate", [-4.5, 0.4, -1.5], [0.8, 0.8, 0.8], [0.7, 0.5, 0.28]);
    b.cube("Sign Post", [4.5, 0.6, -1.5], [0.15, 1.2, 0.15], wood);
    b.cube("Sign", [4.5, 1.3, -1.5], [1.4, 0.7, 0.1], [0.85, 0.7, 0.45]);
    for (i, (x, z)) in [(-12.0, -14.0), (10.0, -12.0), (12.0, -2.0), (-13.0, 2.0)].iter().enumerate() {
        b.cube(&format!("Tree {i} Trunk"), [*x, 1.0, *z], [0.5, 2.0, 0.5], [0.45, 0.3, 0.18]);
        b.ball(&format!("Tree {i}"), [*x, 2.8, *z], 1.3, [0.25, 0.55, 0.22]);
    }
    v["objects"] = Value::Array(b.out);

    // Add the script (tries the possible field layouts of Script)
    for kind in [json!("Text"), json!({"Text": SCRIPT})] {
        let mut s = json!({"name": "Farm rules", "enabled": true, "code": SCRIPT, "source": SCRIPT, "text": SCRIPT,
            "graph": {"nodes": [], "links": [], "next_id": 0}});
        for kk in ["kind", "mode", "ty"] { s[kk] = kind.clone(); }
        let mut t = v.clone();
        t["scripts"] = json!([s]);
        if let Ok(sc) = serde_json::from_value::<Scene>(t) { return sc; }
    }
    eprintln!("farm demo: script not attached, paste farm.rhai from the project folder into Code");
    match serde_json::from_value::<Scene>(v) { Ok(sc) => sc, Err(e) => { eprintln!("farm demo: {e}"); base } }
}

const FARM_INTRO: &str = "How Cozy Farm is built

This farm is made only with the editor: objects in the scene plus one script. No Rust code.
- Objects: Grass, ~Soil r_c plots (4 x 4), ~Crop r_c spheres on each plot, fences, house, trees, Seed Crate and Sign. Click any of them in the editor to move, resize or recolor them. Names starting with ~ are not solid.
- Script: open Code and select Farm rules. A copy is also saved as farm.rhai in the project folder.
- cfg() at the top holds all the numbers: starting coins, rows you own, land price, and each seed's cost, sell price, grow time and color.
- on_update(dt) runs every frame. It grows the planted crops (set_size), colors them when ripe (set_color) and shows coins and help text (show_text).
- on_interact(name) runs when you press E while looking at an object:
  - Soil or crop: plant, or harvest when ripe.
  - Seed Crate: switch seed type.
  - Sign: buy the next row of land.
- State such as coins, what is planted where and when, is kept with set(key, value) and get(key).

Try it: press Play, walk to the field and press E on a soil plot. Then change grow times or prices in cfg() and press Play again.";

const SCRIPT: &str = r##"// Cozy Farm - every game rule lives in this script.
// Change the numbers in cfg() and press Play again.

fn cfg() {
    #{
        start_coins: 10,
        rows_owned: 2,
        rows_total: 4,
        cols: 4,
        row_price: 25,
        seeds: [
            #{ name: "Carrot",  cost: 2, sell: 5,  grow: 6.0,  r: 1.0, g: 0.55, b: 0.1 },
            #{ name: "Tomato",  cost: 4, sell: 11, grow: 12.0, r: 0.9, g: 0.15, b: 0.1 },
            #{ name: "Pumpkin", cost: 8, sell: 26, grow: 20.0, r: 1.0, g: 0.45, b: 0.0 }
        ]
    }
}

fn plot(r, c) { `${r}_${c}` }

fn setup() {
    let c = cfg();
    set("coins", c.start_coins);
    set("rows", c.rows_owned);
    set("seed", 0);
    for r in 0..c.rows_total {
        for col in 0..c.cols {
            let k = plot(r, col);
            set("state_" + k, 0);
            hide("~Crop " + k);
            if r >= c.rows_owned { hide("~Soil " + k); }
        }
    }
    set("ready", 1);
}

fn on_update(dt) {
    if get("ready") != 1 { setup(); }
    let c = cfg();
    for r in 0..get("rows") {
        for col in 0..c.cols {
            let k = plot(r, col);
            if get("state_" + k) == 1 {
                let s = c.seeds[get("type_" + k)];
                let p = (time() - get("planted_" + k)) / s.grow;
                if p >= 1.0 {
                    set("state_" + k, 2);
                    set_size("~Crop " + k, 0.38, 0.38, 0.38);
                    set_color("~Crop " + k, s.r, s.g, s.b);
                } else {
                    let rad = 0.08 + 0.25 * p;
                    set_size("~Crop " + k, rad, rad, rad);
                }
            }
        }
    }
    let s = c.seeds[get("seed")];
    show_text(`Coins: ${get("coins")}   Seed: ${s.name} (${s.cost})   E: soil = plant/harvest, crate = change seed, sign = buy land (${c.row_price})`);
}

fn on_interact(name) {
    let c = cfg();
    if name.starts_with("~Soil ") || name.starts_with("~Crop ") {
        let k = name.sub_string(6);
        let st = get("state_" + k);
        if st == 0 {
            let i = get("seed");
            let s = c.seeds[i];
            if get("coins") < s.cost { message("Not enough coins for " + s.name); return; }
            set("coins", get("coins") - s.cost);
            set("state_" + k, 1);
            set("type_" + k, i);
            set("planted_" + k, time());
            show("~Crop " + k);
            set_size("~Crop " + k, 0.08, 0.08, 0.08);
            set_color("~Crop " + k, 0.3, 0.8, 0.3);
            message("Planted " + s.name);
        } else if st == 1 {
            message("Still growing...");
        } else {
            let s = c.seeds[get("type_" + k)];
            set("coins", get("coins") + s.sell);
            set("state_" + k, 0);
            hide("~Crop " + k);
            message(`Harvested ${s.name}: +${s.sell} coins`);
        }
    } else if name == "Seed Crate" {
        let i = (get("seed") + 1) % c.seeds.len();
        set("seed", i);
        message("Seed: " + c.seeds[i].name);
    } else if name == "Sign" {
        let rows = get("rows");
        if rows >= c.rows_total { message("You own all the land!"); return; }
        if get("coins") < c.row_price { message(`Land costs ${c.row_price} coins`); return; }
        set("coins", get("coins") - c.row_price);
        for col in 0..c.cols { show("~Soil " + plot(rows, col)); }
        set("rows", rows + 1);
        message("You bought a new row of land!");
    }
}
"##;

pub fn convert_old_farms() {
    for mut p in super::list() {
        if p.kind == Kind::Farm && !p.demo {
            let sc = build(&p.dir);
            if let Ok(j) = serde_json::to_string_pretty(&sc) { let _ = fs::write(p.scene_path(), j); }
            p.kind = Kind::Scene;
            p.touch();
        }
    }
}
