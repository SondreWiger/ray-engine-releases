// Project management: every project is a folder in ./projects with project.json
use crate::scene::Scene;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

mod menu;
mod text; pub mod tutorial; pub mod export; mod farm_scene; pub use farm_scene::intro_for;
pub use menu::{menu, overlay, Open};
pub use text::{files, intro};

pub const ROOT: &str = "projects";

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind { Scene, Farm, World, Space }

impl Kind {
    pub const ALL: [Kind; 4] = [Kind::Scene, Kind::Farm, Kind::World, Kind::Space];
    pub fn name(self) -> &'static str {
        match self { Kind::Scene => "3D scene (editor)", Kind::Farm => "Farm game", Kind::World => "Open world", Kind::Space => "Space (orbits)" }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Project {
    pub name: String,
    pub kind: Kind,
    #[serde(default)] pub description: String,
    #[serde(default)] pub demo: bool, #[serde(default)] pub group: String,
    #[serde(default)] pub created: u64,
    #[serde(default)] pub modified: u64,
    #[serde(skip)] pub dir: PathBuf,
}

pub fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

fn slug(s: &str) -> String {
    let mut o = String::new();
    for c in s.chars() {
        if c.is_ascii_alphanumeric() { o.push(c.to_ascii_lowercase()); } else if !o.ends_with('_') { o.push('_'); }
    }
    let o = o.trim_matches('_').to_string();
    if o.is_empty() { "project".into() } else { o }
}

fn free_dir(name: &str) -> PathBuf {
    let base = slug(name);
    let mut d = Path::new(ROOT).join(&base);
    let mut i = 2;
    while d.exists() { d = Path::new(ROOT).join(format!("{base}_{i}")); i += 1; }
    d
}

impl Project {
    pub fn load(dir: &Path) -> Option<Self> {
        let s = fs::read_to_string(dir.join("project.json")).ok()?;
        let mut p: Project = serde_json::from_str(&s).ok()?;
        p.dir = dir.to_path_buf();
        Some(p)
    }
    pub fn save(&self) {
        let _ = fs::create_dir_all(&self.dir);
        if let Ok(s) = serde_json::to_string_pretty(self) { let _ = fs::write(self.dir.join("project.json"), s); }
    }
    pub fn scene_path(&self) -> PathBuf { self.dir.join("scene.json") }
    pub fn notes_path(&self) -> PathBuf { self.dir.join("notes.md") }
    pub fn touch(&mut self) { self.modified = now(); self.save(); }
}

pub fn list() -> Vec<Project> {
    let mut v = Vec::new();
    if let Ok(rd) = fs::read_dir(ROOT) {
        for e in rd.flatten() {
            let p = e.path();
            let hidden = p.file_name().map(|n| n.to_string_lossy().starts_with('.')).unwrap_or(true);
            if !p.is_dir() || hidden { continue; }
            if let Some(pr) = Project::load(&p) { v.push(pr); }
        }
    }
    v.sort_by(|a, b| b.modified.cmp(&a.modified));
    v
}

fn empty_scene() -> Scene {
    let mut s = Scene::demo();
    s.objects.retain(|o| o.name == "Floor");
    s.scripts.clear();
    s
}

fn write_scene(p: &Project, s: &Scene) {
    if let Ok(j) = serde_json::to_string_pretty(s) { let _ = fs::write(p.scene_path(), j); }
}

pub fn create(name: &str, kind: Kind, from_demo: bool) -> Project {
    let name = if name.trim().is_empty() { "Untitled".to_string() } else { name.trim().to_string() };
    let p = Project { dir: free_dir(&name), name, kind, description: String::new(), demo: false, created: now(), modified: now(), group: String::new() };
    p.save();
    if kind == Kind::Scene { write_scene(&p, &if from_demo { Scene::demo() } else { empty_scene() }); }
    let _ = fs::write(p.notes_path(), format!("# {}\n\nWrite your plans and notes here.\n", p.name));
    p
}

fn copy_dir(a: &Path, b: &Path) -> std::io::Result<()> {
    fs::create_dir_all(b)?;
    for e in fs::read_dir(a)? {
        let e = e?;
        let t = b.join(e.file_name());
        if e.path().is_dir() { copy_dir(&e.path(), &t)?; } else { fs::copy(e.path(), t)?; }
    }
    Ok(())
}

pub fn duplicate(p: &Project) -> Option<Project> {
    let name = format!("{} copy", p.name.trim_start_matches("Demo: "));
    let dir = free_dir(&name);
    copy_dir(&p.dir, &dir).ok()?;
    let mut n = p.clone();
    n.name = name; n.dir = dir; n.demo = false; n.created = now();
    n.touch();
    Some(n)
}

pub fn delete(p: &Project) {
    let trash = Path::new(ROOT).join(".trash");
    let _ = fs::create_dir_all(&trash);
    let folder = p.dir.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    let _ = fs::rename(&p.dir, trash.join(format!("{folder}_{}", now())));
}

pub fn open_folder(dir: &Path) {
    let _ = std::process::Command::new("open").arg(dir).spawn();
}

struct DemoDef { folder: &'static str, name: &'static str, kind: Kind, desc: &'static str }

const DEMOS: [DemoDef; 5] = [
    DemoDef { folder: "demo_orbit_ship", name: "Demo: Ship in Orbit", kind: Kind::Space,
        desc: "A small ship in a 400 km Earth orbit with four outward cameras. Burn, warp time, pop screens out to displays." },
    DemoDef { folder: "demo_editor_showcase", name: "Demo: Editor Showcase", kind: Kind::Scene,
        desc: "The built-in 3D scene: shapes, mirror, lights. Open it in the editor and press Play." },
    DemoDef { folder: "demo_cozy_farm_v2", name: "Demo: Cozy Farm", kind: Kind::Scene,
        desc: "A farming game made in the editor: objects plus one Rhai script. Tweak cfg() in Code." },
    DemoDef { folder: "demo_open_world", name: "Demo: Open World", kind: Kind::World,
        desc: "Endless streamed GPU terrain with LOD, water, sky and walking (J = fly)." },
    DemoDef { folder: "demo_tutorial_cake", name: "Demo: Lever, Door, Cake", kind: Kind::Scene, desc: "Pull a lever to open a door, then eat the cake. Made only with objects + the Story tab." },
];

pub fn ensure_demos() { farm_scene::migrate(); farm_scene::convert_old_farms();
    for d in DEMOS.iter() {
        let dir = Path::new(ROOT).join(d.folder);
        if dir.join("project.json").exists() { continue; }
        let p = Project { name: d.name.into(), kind: d.kind, description: d.desc.into(), demo: true, created: now(), modified: 0, dir, group: String::new() };
        p.save();
        if d.kind == Kind::Scene { let sc = if d.folder == farm_scene::FOLDER { farm_scene::build(&p.dir) } else if d.folder == tutorial::FOLDER { tutorial::scene() } else { Scene::demo() }; write_scene(&p, &sc); if d.folder == tutorial::FOLDER { tutorial::story().save_beside(&p.scene_path()); } }
        let _ = fs::write(p.notes_path(), intro_for(&p));
    }
}
