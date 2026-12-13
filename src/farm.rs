//! Demo game: an isometric cozy farm.
use crate::camera::{Camera, Projection};
use crate::lighting::lerp;
use crate::math::{Ray, Vec3};
use crate::renderer;
use crate::scene::{Material, Object, Scene};
use crate::style::{Style, PRESETS};
use eframe::egui;
use std::time::Instant;

const MAX: usize = 10;    // largest farm is MAX x MAX plots
const TILE: f32 = 1.25;   // world size of one plot
const GOLD: [u8; 3] = [255, 215, 80];
const GREEN: [u8; 3] = [150, 235, 110];
const RED: [u8; 3] = [255, 120, 100];
const WHITE: [u8; 3] = [240, 240, 240];

#[derive(Clone, Copy, PartialEq)]
pub enum Crop { Wheat, Carrot, Tomato, Pumpkin }

impl Crop {
    const ALL: [Crop; 4] = [Crop::Wheat, Crop::Carrot, Crop::Tomato, Crop::Pumpkin];
    fn name(self) -> &'static str { ["Wheat", "Carrot", "Tomato", "Pumpkin"][self as usize] }
    fn grow(self) -> f32 { [8.0, 15.0, 22.0, 35.0][self as usize] }   // seconds to ripen
    fn sell(self) -> u32 { [5, 12, 20, 45][self as usize] }           // coins per harvest
    fn seed_cost(self) -> u32 { [2, 5, 9, 18][self as usize] }
    fn color(self) -> Vec3 {
        [Vec3::new(0.95, 0.8, 0.3), Vec3::new(1.0, 0.5, 0.1),
         Vec3::new(0.9, 0.15, 0.1), Vec3::new(0.95, 0.5, 0.08)][self as usize]
    }
}

#[derive(Clone, Copy)]
enum Tile { Empty, Growing(Crop, f32) }

#[derive(Clone, Copy, PartialEq)]
pub enum Character { Farmer, Robot, Slime, Knight }

impl Character {
    const ALL: [Character; 4] = [Character::Farmer, Character::Robot, Character::Slime, Character::Knight];
    fn name(self) -> &'static str { ["Farmer", "Robot", "Slime", "Knight"][self as usize] }
}

struct Popup { pos: Vec3, text: String, age: f32, color: [u8; 3] }
struct Spark { pos: Vec3, vel: Vec3, age: f32, color: Vec3 }

fn mat(c: Vec3, refl: f32, em: f32) -> Material {
    let mut m = Material::color(c);
    m.reflectivity = refl;
    m.emissive = em;
    m
}

fn tile_pos(i: usize, j: usize) -> Vec3 {
    let c = (MAX as f32 - 1.0) * 0.5;
    Vec3::new((i as f32 - c) * TILE, 0.0, (j as f32 - c) * TILE)
}

fn tile_at(p: Vec3) -> Option<(usize, usize)> {
    let c = (MAX as f32 - 1.0) * 0.5;
    let i = (p.x / TILE + c + 0.5).floor();
    let j = (p.z / TILE + c + 0.5).floor();
    if i < 0.0 || j < 0.0 || i >= MAX as f32 || j >= MAX as f32 { None } else { Some((i as usize, j as usize)) }
}

/// Which plot is under this ray (hits the soil height)
fn ground_tile(ray: &Ray) -> Option<(usize, usize)> {
    if ray.dir.y >= -1e-4 { return None; }
    let t = (0.16 - ray.origin.y) / ray.dir.y;
    tile_at(ray.at(t))
}

fn crop_parts(o: &mut Vec<Object>, crop: Crop, g: f32, base: Vec3, t: f32) {
    let top = 0.16;
    let k = g.min(1.0);
    let glow = if g >= 1.0 { 0.2 + 0.15 * (t * 4.0).sin() } else { 0.0 }; // ripe crops pulse
    let green = Vec3::new(0.35, 0.75, 0.25);
    let sp = |o: &mut Vec<Object>, c: Vec3, r: f32, col: Vec3, em: f32| {
        o.push(Object::sphere("Crop", c, r, col, 0.0).with(mat(col, 0.0, em)))
    };
    let (x, z) = (base.x, base.z);
    if k < 0.3 {
        sp(o, Vec3::new(x, top + 0.05 + 0.15 * k, z), 0.06 + 0.25 * k, green, 0.0);
        return;
    }
    match crop {
        Crop::Wheat => {
            let h = 0.2 + 0.6 * k;
            let col = lerp(Vec3::new(0.45, 0.7, 0.25), crop.color(), k);
            for (dx, dz) in [(-0.2f32, -0.2f32), (0.2, -0.2), (-0.2, 0.2), (0.2, 0.2), (0.0, 0.0)] {
                o.push(Object::cuboid("Crop", Vec3::new(x + dx, top + h * 0.5, z + dz),
                    Vec3::new(0.06, h, 0.06), col).with(mat(col, 0.0, glow)));
                o.push(Object::cuboid("Crop", Vec3::new(x + dx, top + h + 0.06, z + dz),
                    Vec3::new(0.11, 0.16, 0.11), col).with(mat(col * 1.1, 0.0, glow)));
            }
        }
        Crop::Carrot => {
            sp(o, Vec3::new(x, top + 0.2 + 0.15 * k, z), 0.12 + 0.12 * k, green, 0.0);
            if k > 0.6 { sp(o, Vec3::new(x, top + 0.03, z), 0.17, crop.color(), glow); }
        }
        Crop::Tomato => {
            sp(o, Vec3::new(x, top + 0.25 + 0.15 * k, z), 0.18 + 0.15 * k, Vec3::new(0.2, 0.55, 0.2), 0.0);
            if k > 0.6 {
                let col = lerp(green, crop.color(), ((k - 0.6) / 0.4).min(1.0));
                for a in 0..3 {
                    let ang = a as f32 * 2.1;
                    sp(o, Vec3::new(x + ang.cos() * 0.24, top + 0.3 + 0.1 * k, z + ang.sin() * 0.24),
                       0.07 + 0.04 * k, col, glow);
                }
            }
        }
        Crop::Pumpkin => {
            sp(o, Vec3::new(x - 0.28, top + 0.08, z - 0.22), 0.14, green, 0.0);
            let r = 0.1 + 0.3 * k;
            sp(o, Vec3::new(x, top + r * 0.85, z), r, lerp(Vec3::new(0.4, 0.6, 0.2), crop.color(), k), glow);
        }
    }
}

fn fence(o: &mut Vec<Object>, a: Vec3, b: Vec3, n: usize) {
    let wood = Vec3::new(0.55, 0.38, 0.2);
    for k in 0..=n {
        let f = k as f32 * TILE;
        for p in [Vec3::new(a.x + f, 0.3, a.z), Vec3::new(a.x + f, 0.3, b.z),
                  Vec3::new(a.x, 0.3, a.z + f), Vec3::new(b.x, 0.3, a.z + f)] {
            o.push(Object::cuboid("Post", p, Vec3::new(0.12, 0.6, 0.12), wood));
        }
    }
    let (mx, mz) = ((a.x + b.x) * 0.5, (a.z + b.z) * 0.5);
    for y in [0.22f32, 0.45] {
        for z in [a.z, b.z] {
            o.push(Object::cuboid("Rail", Vec3::new(mx, y, z), Vec3::new(b.x - a.x, 0.06, 0.05), wood));
        }
        for x in [a.x, b.x] {
            o.push(Object::cuboid("Rail", Vec3::new(x, y, mz), Vec3::new(0.05, 0.06, b.z - a.z), wood));
        }
    }
}

fn scenery(o: &mut Vec<Object>, night: f32, t: f32) {
    // House (door faces the farm)
    let hp = Vec3::new(-9.5, 0.0, -1.5);
    let cuboid = |o: &mut Vec<Object>, off: Vec3, size: Vec3, col: Vec3, em: f32| {
        o.push(Object::cuboid("House", hp + off, size, col).with(mat(col, 0.0, em)))
    };
    cuboid(o, Vec3::new(0.0, 1.0, 0.0), Vec3::new(3.0, 2.0, 2.6), Vec3::new(0.93, 0.86, 0.72), 0.0);
    cuboid(o, Vec3::new(0.0, 2.25, 0.0), Vec3::new(3.4, 0.5, 3.0), Vec3::new(0.75, 0.28, 0.22), 0.0);
    cuboid(o, Vec3::new(0.0, 2.65, 0.0), Vec3::new(2.6, 0.3, 2.2), Vec3::new(0.68, 0.24, 0.2), 0.0);
    cuboid(o, Vec3::new(0.9, 2.9, -0.6), Vec3::new(0.35, 0.8, 0.35), Vec3::new(0.5, 0.45, 0.45), 0.0);
    cuboid(o, Vec3::new(1.51, 0.6, 0.4), Vec3::new(0.06, 1.2, 0.7), Vec3::new(0.45, 0.28, 0.15), 0.0);
    let win = Vec3::new(1.0, 0.85, 0.45);
    let glow = 0.2 + night * 1.5; // windows light up at night
    cuboid(o, Vec3::new(1.51, 1.25, -0.6), Vec3::new(0.06, 0.5, 0.6), win, glow);
    cuboid(o, Vec3::new(-0.6, 1.25, 1.31), Vec3::new(0.6, 0.5, 0.06), win, glow);

    // Pond
    o.push(Object::cuboid("Pond edge", Vec3::new(8.6, 0.01, 4.2), Vec3::new(4.2, 0.03, 3.2), Vec3::new(0.6, 0.6, 0.58)));
    let water = Vec3::new(0.25, 0.5, 0.75);
    o.push(Object::cuboid("Pond", Vec3::new(8.6, 0.02, 4.2), Vec3::new(3.6, 0.05, 2.6), water).with(mat(water, 0.55, 0.0)));

    // Trees, gently swaying
    let trees = [(-12.0f32, -8.0f32), (-7.5, -11.0), (2.5, -11.5), (9.5, -9.5), (12.0, -1.5),
                 (11.5, 8.5), (-12.0, 6.5), (-5.0, 11.5), (4.0, 11.0)];
    for (i, &(x, z)) in trees.iter().enumerate() {
        let h = 1.0 + (i % 3) as f32 * 0.3;
        let sway = (t * 1.5 + i as f32).sin() * 0.03;
        o.push(Object::cuboid("Trunk", Vec3::new(x, h * 0.5, z), Vec3::new(0.35, h, 0.35), Vec3::new(0.45, 0.3, 0.18)));
        let leaf = Vec3::new(0.25 + 0.05 * (i % 2) as f32, 0.55, 0.25);
        o.push(Object::sphere("Leaves", Vec3::new(x + sway, h + 0.6, z), 0.95, leaf, 0.0));
        o.push(Object::sphere("Leaves", Vec3::new(x + 0.35 + sway, h + 1.2, z - 0.2), 0.6, leaf * 1.15, 0.0));
    }

    for &(x, z, r) in &[(6.5f32, -6.5f32, 0.35f32), (-6.8, 7.5, 0.45), (7.2, 7.0, 0.3)] {
        o.push(Object::sphere("Rock", Vec3::new(x, r * 0.6, z), r, Vec3::new(0.55, 0.55, 0.52), 0.0));
    }

    // Lamp posts by the house
    let warm = Vec3::new(1.0, 0.8, 0.4);
    for &(x, z) in &[(-7.5f32, -3.2f32), (-7.5, 0.8)] {
        o.push(Object::cuboid("Lamp post", Vec3::new(x, 0.7, z), Vec3::new(0.1, 1.4, 0.1), Vec3::new(0.15, 0.15, 0.18)));
        o.push(Object::sphere("Lamp", Vec3::new(x, 1.5, z), 0.15, warm, 0.0).with(mat(warm, 0.0, 0.3 + night * 2.0)));
    }
}

/// The player model, built from boxes and spheres
fn character_parts(o: &mut Vec<Object>, kind: Character, p: Vec3, f: Vec3, walk: f32) {
    let s = Vec3::new(-f.z, 0.0, f.x); // sideways
    let bob = walk.sin().abs() * 0.06;
    let at = |y: f32| p + Vec3::new(0.0, y + bob, 0.0);
    let bx = |o: &mut Vec<Object>, c: Vec3, size: Vec3, col: Vec3, refl: f32, em: f32| {
        o.push(Object::cuboid("Player", c, size, col).with(mat(col, refl, em)))
    };
    let sp = |o: &mut Vec<Object>, c: Vec3, r: f32, col: Vec3, refl: f32, em: f32| {
        o.push(Object::sphere("Player", c, r, col, 0.0).with(mat(col, refl, em)))
    };
    let dark = Vec3::new(0.08, 0.08, 0.1);
    match kind {
        Character::Farmer => {
            let straw = Vec3::new(0.9, 0.78, 0.4);
            bx(o, p + Vec3::new(0.0, 0.2, 0.0), Vec3::new(0.34, 0.4, 0.22), Vec3::new(0.25, 0.35, 0.6), 0.0, 0.0);
            bx(o, at(0.62), Vec3::new(0.46, 0.44, 0.3), Vec3::new(0.8, 0.25, 0.2), 0.0, 0.0);
            sp(o, at(1.03), 0.21, Vec3::new(0.95, 0.75, 0.6), 0.0, 0.0);
            bx(o, at(1.2), Vec3::new(0.62, 0.05, 0.62), straw, 0.0, 0.0);
            bx(o, at(1.3), Vec3::new(0.32, 0.18, 0.32), straw, 0.0, 0.0);
            for k in [-1.0f32, 1.0] { sp(o, at(1.06) + f * 0.19 + s * (0.08 * k), 0.035, dark, 0.0, 0.0); }
        }
        Character::Robot => {
            let metal = Vec3::new(0.6, 0.65, 0.7);
            bx(o, p + Vec3::new(0.0, 0.18, 0.0), Vec3::new(0.36, 0.36, 0.26), Vec3::new(0.25, 0.25, 0.28), 0.0, 0.0);
            bx(o, at(0.62), Vec3::new(0.55, 0.55, 0.4), metal, 0.35, 0.0);
            bx(o, at(1.08), Vec3::new(0.42, 0.32, 0.36), metal, 0.35, 0.0);
            bx(o, at(1.32), Vec3::new(0.04, 0.16, 0.04), dark, 0.0, 0.0);
            sp(o, at(1.43), 0.06, Vec3::new(1.0, 0.2, 0.2), 0.0, 1.0);
            for k in [-1.0f32, 1.0] { sp(o, at(1.1) + f * 0.19 + s * (0.09 * k), 0.05, Vec3::new(0.3, 0.9, 1.0), 0.0, 1.2); }
        }
        Character::Slime => {
            let goo = Vec3::new(0.35, 0.85, 0.4);
            sp(o, at(0.42), 0.42 + bob, goo, 0.25, 0.05);
            sp(o, at(0.78), 0.18, goo, 0.25, 0.05);
            for k in [-1.0f32, 1.0] {
                sp(o, at(0.55) + f * 0.36 + s * (0.14 * k), 0.09, Vec3::new(1.0, 1.0, 1.0), 0.0, 0.0);
                sp(o, at(0.55) + f * 0.43 + s * (0.14 * k), 0.045, dark, 0.0, 0.0);
            }
        }
        Character::Knight => {
            let steel = Vec3::new(0.8, 0.82, 0.86);
            bx(o, p + Vec3::new(0.0, 0.2, 0.0), Vec3::new(0.36, 0.4, 0.26), Vec3::new(0.3, 0.3, 0.32), 0.0, 0.0);
            bx(o, at(0.64), Vec3::new(0.5, 0.46, 0.34), steel, 0.45, 0.0);
            bx(o, at(0.44), Vec3::new(0.52, 0.06, 0.36), Vec3::new(0.85, 0.65, 0.2), 0.3, 0.0);
            sp(o, at(1.05), 0.22, steel, 0.45, 0.0);
            for k in [-1.0f32, 1.0] { sp(o, at(1.07) + f * 0.2 + s * (0.07 * k), 0.035, dark, 0.0, 0.0); }
            sp(o, at(1.33), 0.1, Vec3::new(0.85, 0.15, 0.15), 0.0, 0.0);
            sp(o, at(1.3) - f * 0.12, 0.08, Vec3::new(0.85, 0.15, 0.15), 0.0, 0.0);
        }
    }
}


pub struct FarmGame {
    tiles: [[Tile; MAX]; MAX],
    size: usize,
    coins: u32,
    seeds: [u32; 4],
    selected: usize,
    fertilizer: u32,
    harvested: u32,
    player: Vec3,
    facing: Vec3,
    walk: f32,
    target: Option<(usize, usize)>,
    character: Character,
    cam: Camera,
    scene: Scene,
    popups: Vec<Popup>,
    sparks: Vec<Spark>,
    hover: Option<(usize, usize)>,
    texture: Option<egui::TextureHandle>,
    pixels: Vec<u8>,
    render_scale: f32,
    auto_res: bool,
    last_frame: Instant,
    fps: f32,
    time: f32,
    rng: u32,
    show_shop: bool,
    show_settings: bool,
    visuals_set: bool,
    pub back_to_menu: bool,
}

impl Default for FarmGame {
    fn default() -> Self {
        let mut cam = Camera::new(Vec3::default());
        cam.projection = Projection::Isometric;
        cam.yaw = std::f32::consts::FRAC_PI_4;
        cam.ortho_size = 7.0;
        let mut scene = Scene::default();
        scene.style = Style::preset("Cozy Toon");
        scene.env.sun_elevation = 55.0;
        scene.env.sun_azimuth = 220.0;
        scene.env.ambient = 0.5;
        scene.env.ao_samples = 2;
        let mut g = Self {
            tiles: [[Tile::Empty; MAX]; MAX], size: 3, coins: 15, seeds: [6, 0, 0, 0], selected: 0,
            fertilizer: 0, harvested: 0,
            player: Vec3::new(0.0, 0.0, 3.2), facing: Vec3::new(0.0, 0.0, -1.0), walk: 0.0,
            target: None, character: Character::Farmer, cam, scene,
            popups: Vec::new(), sparks: Vec::new(), hover: None,
            texture: None, pixels: Vec::new(), render_scale: 3.0, auto_res: true,
            last_frame: Instant::now(), fps: 60.0, time: 0.0, rng: 0xC0FF_EE11,
            show_shop: false, show_settings: false, visuals_set: false, back_to_menu: false,
        };
        let p = g.player;
        g.cam.look_at(p, 40.0);
        g
    }
}

impl eframe::App for FarmGame {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.visuals_set = true;
        let now = Instant::now();
        let dt = (now - self.last_frame).as_secs_f32().min(0.1);
        self.last_frame = now;
        self.fps = self.fps * 0.9 + (1.0 / dt.max(1e-4)) * 0.1;

        self.handle_input(ctx, dt);
        self.simulate(dt);
        self.update_camera(dt);
        self.build_scene();
        self.viewport(ctx);
        self.hud(ctx);

        if self.auto_res {
            if self.fps < 28.0 { self.render_scale = (self.render_scale * 1.03).min(6.0); }
            else if self.fps > 40.0 { self.render_scale = (self.render_scale * 0.98).max(1.0); }
        }
        ctx.request_repaint();
    }
}

fn set_cozy_visuals(ctx: &egui::Context) {
    let mut v = egui::Visuals::dark();
    v.window_rounding = egui::Rounding::same(12.0);
    v.window_fill = egui::Color32::from_rgba_unmultiplied(48, 36, 28, 240);
    v.panel_fill = egui::Color32::from_rgb(48, 36, 28);
    v.widgets.inactive.weak_bg_fill = egui::Color32::from_rgb(92, 66, 44);
    v.widgets.inactive.bg_fill = egui::Color32::from_rgb(92, 66, 44);
    v.widgets.hovered.weak_bg_fill = egui::Color32::from_rgb(130, 94, 58);
    v.widgets.active.weak_bg_fill = egui::Color32::from_rgb(160, 116, 66);
    v.selection.bg_fill = egui::Color32::from_rgb(120, 170, 70);
    ctx.set_visuals(v);
}

impl FarmGame {
    fn region(&self) -> (usize, usize) {
        let lo = (MAX - self.size) / 2;
        (lo, lo + self.size)
    }
    fn unlocked(&self, i: usize, j: usize) -> bool {
        let (lo, hi) = self.region();
        i >= lo && i < hi && j >= lo && j < hi
    }
    fn expand_cost(&self) -> u32 { 20 * (self.size as u32 - 1).pow(2) }
    fn fert_cost(&self) -> u32 { 50 * (self.fertilizer + 1).pow(2) }

    fn popup(&mut self, pos: Vec3, text: String, color: [u8; 3]) {
        self.popups.push(Popup { pos, text, age: 0.0, color });
    }

    fn handle_input(&mut self, ctx: &egui::Context, dt: f32) {
        if ctx.wants_keyboard_input() { return; }
        let (w, a, s, d, q, e, b, nums, scroll) = ctx.input(|i| (
            i.key_down(egui::Key::W), i.key_down(egui::Key::A), i.key_down(egui::Key::S), i.key_down(egui::Key::D),
            i.key_pressed(egui::Key::Q), i.key_pressed(egui::Key::E), i.key_pressed(egui::Key::B),
            [i.key_pressed(egui::Key::Num1), i.key_pressed(egui::Key::Num2),
             i.key_pressed(egui::Key::Num3), i.key_pressed(egui::Key::Num4)],
            i.smooth_scroll_delta.y,
        ));
        for k in 0..4 { if nums[k] { self.selected = k; } }
        if b { self.show_shop = !self.show_shop; }
        if q { self.cam.yaw -= std::f32::consts::FRAC_PI_2; }
        if e { self.cam.yaw += std::f32::consts::FRAC_PI_2; }
        if scroll != 0.0 {
            self.cam.ortho_size = (self.cam.ortho_size * (1.0 - scroll * 0.002)).clamp(3.0, 20.0);
        }
        let (f, r) = (self.cam.flat_forward(), self.cam.flat_right());
        let mut mv = Vec3::default();
        if w { mv = mv + f; }
        if s { mv = mv - f; }
        if d { mv = mv + r; }
        if a { mv = mv - r; }
        if mv.length() > 0.0 {
            self.target = None;
            self.move_player(mv.normalize(), dt);
        }
    }

    fn move_player(&mut self, dir: Vec3, dt: f32) {
        self.player = self.player + dir * (4.0 * dt);
        self.player.x = self.player.x.clamp(-14.0, 14.0);
        self.player.z = self.player.z.clamp(-14.0, 14.0);
        self.facing = dir;
        self.walk += dt * 10.0;
    }

    fn simulate(&mut self, dt: f32) {
        self.time += dt;
        let env = &mut self.scene.env;
        if env.day_cycle {
            env.sun_elevation += env.cycle_speed * dt;
            if env.sun_elevation > 270.0 { env.sun_elevation -= 360.0; }
        }

        let speed = 1.0 + 0.3 * self.fertilizer as f32;
        for row in self.tiles.iter_mut() {
            for t in row.iter_mut() {
                if let Tile::Growing(_, g) = t { *g += dt * speed; }
            }
        }

        if let Some((i, j)) = self.target {
            let mut to = tile_pos(i, j) - self.player;
            to.y = 0.0;
            let dist = to.length();
            if dist > 0.85 { self.move_player(to * (1.0 / dist), dt); }
            else { self.target = None; self.act(i, j); }
        }

        for p in &mut self.popups { p.age += dt; }
        self.popups.retain(|p| p.age < 1.5);
        for s in &mut self.sparks {
            s.pos = s.pos + s.vel * dt;
            s.vel.y -= 6.0 * dt;
            s.age += dt;
        }
        self.sparks.retain(|s| s.age < 1.0);
    }

    fn act(&mut self, i: usize, j: usize) {
        let pos = tile_pos(i, j) + Vec3::new(0.0, 0.8, 0.0);
        match self.tiles[i][j] {
            Tile::Growing(crop, g) if g >= crop.grow() => {
                self.coins += crop.sell();
                self.harvested += 1;
                self.tiles[i][j] = Tile::Empty;
                self.popup(pos, format!("+{} coins", crop.sell()), GOLD);
                if self.harvested % 3 == 0 {
                    self.seeds[crop as usize] += 1;
                    self.popup(pos + Vec3::new(0.0, 0.4, 0.0), format!("+1 {} seed", crop.name()), GREEN);
                }
                for _ in 0..14 {
                    let vx = crate::physics::rand(&mut self.rng) - 0.5;
                    let vy = crate::physics::rand(&mut self.rng);
                    let vz = crate::physics::rand(&mut self.rng) - 0.5;
                    let vel = Vec3::new(vx * 3.0, 2.5 + vy * 2.0, vz * 3.0);
                    self.sparks.push(Spark { pos: tile_pos(i, j) + Vec3::new(0.0, 0.4, 0.0), vel, age: 0.0, color: crop.color() });
                }
            }
            Tile::Growing(crop, g) => {
                let pct = (g / crop.grow() * 100.0) as u32;
                self.popup(pos, format!("{} {}%", crop.name(), pct), WHITE);
            }
            Tile::Empty => {
                let c = Crop::ALL[self.selected];
                if self.seeds[self.selected] > 0 {
                    self.seeds[self.selected] -= 1;
                    self.tiles[i][j] = Tile::Growing(c, 0.0);
                    self.popup(pos, format!("Planted {}", c.name()), GREEN);
                } else {
                    self.popup(pos, format!("No {} seeds - open the shop (B)", c.name()), RED);
                }
            }
        }
    }

    fn update_camera(&mut self, dt: f32) {
        let target = self.player + Vec3::new(0.0, 0.5, 0.0);
        let k = (dt * 6.0).min(1.0);
        if self.cam.is_ortho() {
            let want = target - self.cam.forward() * 40.0;
            self.cam.position = lerp(self.cam.position, want, k);
        } else {
            self.cam.pitch = -0.45;
            let z = self.cam.ortho_size;
            let want = target - self.cam.flat_forward() * (z * 0.9) + Vec3::new(0.0, z * 0.55, 0.0);
            self.cam.position = lerp(self.cam.position, want, k);
        }
    }

    fn tile_info(&self, (i, j): (usize, usize)) -> String {
        if !self.unlocked(i, j) { return "Locked land - expand your farm in the shop".into(); }
        match self.tiles[i][j] {
            Tile::Empty => {
                let c = Crop::ALL[self.selected];
                format!("Empty plot - click to plant {} ({} seeds)", c.name(), self.seeds[self.selected])
            }
            Tile::Growing(c, g) if g >= c.grow() => format!("{} is ready! Click to harvest (+{})", c.name(), c.sell()),
            Tile::Growing(c, g) => format!("{}: {}% grown, {:.0}s left", c.name(),
                (g / c.grow() * 100.0) as u32,
                (c.grow() - g) / (1.0 + 0.3 * self.fertilizer as f32)),
        }
    }

    fn build_scene(&mut self) {
        let night = 1.0 - self.scene.env.sun_visibility();
        let t = self.time;
        let mut o: Vec<Object> = Vec::with_capacity(900);
        o.push(Object::plane("Grass", Vec3::default(), Vec3::new(0.0, 1.0, 0.0))
            .with(Material::color(Vec3::new(0.36, 0.62, 0.27))));

        let (lo, hi) = self.region();
        let a = tile_pos(lo, lo) - Vec3::new(TILE * 0.5, 0.0, TILE * 0.5);
        let b = tile_pos(hi - 1, hi - 1) + Vec3::new(TILE * 0.5, 0.0, TILE * 0.5);
        let mid = (a + b) * 0.5;
        let ext = b - a;
        o.push(Object::cuboid("Path", Vec3::new(mid.x, 0.01, mid.z),
            Vec3::new(ext.x + 0.7, 0.02, ext.z + 0.7), Vec3::new(0.72, 0.6, 0.42)));

        if self.show_shop && self.size < MAX {
            let lo2 = (MAX - self.size - 1) / 2;
            let hi2 = lo2 + self.size + 1;
            let c = Vec3::new(0.9, 0.85, 0.5);
            for i in lo2..hi2 {
                for j in lo2..hi2 {
                    if self.unlocked(i, j) { continue; }
                    let p = tile_pos(i, j);
                    o.push(Object::cuboid("Preview", Vec3::new(p.x, 0.03, p.z), Vec3::new(TILE * 0.85, 0.04, TILE * 0.85), c)
                        .with(mat(c, 0.0, 0.25 + 0.15 * (t * 3.0).sin())));
                }
            }
        }

        for i in lo..hi {
            for j in lo..hi {
                let p = tile_pos(i, j);
                let hov = self.hover == Some((i, j));
                let soil = if hov { Vec3::new(0.5, 0.34, 0.2) } else { Vec3::new(0.36, 0.23, 0.13) };
                o.push(Object::cuboid("Soil", Vec3::new(p.x, 0.08, p.z), Vec3::new(TILE * 0.9, 0.16, TILE * 0.9), soil)
                    .with(mat(soil, 0.0, if hov { 0.15 } else { 0.0 })));
                if let Tile::Growing(crop, g) = self.tiles[i][j] {
                    crop_parts(&mut o, crop, g / crop.grow(), p, t);
                }
            }
        }

        fence(&mut o, a, b, self.size);
        scenery(&mut o, night, t);

        if let Some((i, j)) = self.target {
            let c = Vec3::new(1.0, 0.9, 0.3);
            o.push(Object::sphere("Marker", tile_pos(i, j) + Vec3::new(0.0, 1.2 + (t * 5.0).sin() * 0.1, 0.0), 0.1, c, 0.0)
                .with(mat(c, 0.0, 1.5)));
        }
        character_parts(&mut o, self.character, self.player, self.facing, self.walk);
        for s in &self.sparks {
            o.push(Object::sphere("Spark", s.pos, (0.07 * (1.0 - s.age)).max(0.01), s.color, 0.0)
                .with(mat(s.color, 0.0, 1.5)));
        }
        self.scene.objects = o;
    }
    fn viewport(&mut self, ctx: &egui::Context) {
        egui::CentralPanel::default().frame(egui::Frame::none()).show(ctx, |ui| {
            let size = ui.available_size();
            let ppp = ctx.pixels_per_point();
            let w = ((size.x * ppp / self.render_scale) as usize).max(8);
            let h = ((size.y * ppp / self.render_scale) as usize).max(8);
            self.pixels.resize(w * h * 4, 0);
            renderer::render(&self.scene, &self.cam, &mut self.pixels, w, h, None, 1, true);

            let image = egui::ColorImage::from_rgba_unmultiplied([w, h], &self.pixels);
            let opts = egui::TextureOptions::LINEAR;
            match &mut self.texture {
                Some(t) => t.set(image, opts),
                None => self.texture = Some(ctx.load_texture("farm_view", image, opts)),
            }
            let tex_id = self.texture.as_ref().unwrap().id();
            let response = ui.add(egui::Image::new((tex_id, size)).fit_to_exact_size(size)
                .sense(egui::Sense::click()));
            let rect = response.rect;

            // Which plot is under the mouse?
            self.hover = None;
            if let Some(pos) = response.hover_pos() {
                let local = pos - rect.min;
                let px = ((local.x / rect.width()) * w as f32) as usize;
                let py = ((local.y / rect.height()) * h as f32) as usize;
                let ray = self.cam.ray_for_pixel(px.min(w - 1), py.min(h - 1), w, h);
                self.hover = ground_tile(&ray);
            }
            if response.clicked() {
                if let Some((i, j)) = self.hover {
                    if self.unlocked(i, j) {
                        self.target = Some((i, j));
                    } else {
                        self.popup(tile_pos(i, j) + Vec3::new(0.0, 0.6, 0.0), "Locked - expand in the shop (B)".into(), RED);
                    }
                }
            }

            let painter = ui.painter();
            // Floating text (+coins, planted, etc.)
            for p in &self.popups {
                let world = p.pos + Vec3::new(0.0, p.age * 0.8, 0.0);
                if let Some((sx, sy)) = self.cam.project(world, rect.width(), rect.height()) {
                    let a = ((1.0 - p.age / 1.5).max(0.0) * 255.0) as u8;
                    let pt = rect.min + egui::vec2(sx, sy);
                    let font = egui::FontId::proportional(22.0);
                    painter.text(pt + egui::vec2(2.0, 2.0), egui::Align2::CENTER_CENTER, &p.text, font.clone(),
                        egui::Color32::from_rgba_unmultiplied(0, 0, 0, a / 2));
                    painter.text(pt, egui::Align2::CENTER_CENTER, &p.text, font,
                        egui::Color32::from_rgba_unmultiplied(p.color[0], p.color[1], p.color[2], a));
                }
            }
            // Tooltip next to the cursor
            if let (Some(t), Some(pos)) = (self.hover, response.hover_pos()) {
                let galley = painter.layout_no_wrap(self.tile_info(t), egui::FontId::proportional(15.0), egui::Color32::WHITE);
                let r = egui::Rect::from_min_size(pos + egui::vec2(18.0, 18.0), galley.size()).expand(6.0);
                painter.rect_filled(r, 6.0, egui::Color32::from_rgba_unmultiplied(30, 22, 16, 220));
                painter.galley(r.min + egui::vec2(6.0, 6.0), galley, egui::Color32::WHITE);
            }
        });
    }

    fn hud(&mut self, ctx: &egui::Context) {
        let gold = egui::Color32::from_rgb(GOLD[0], GOLD[1], GOLD[2]);

        // Top bar
        egui::Area::new(egui::Id::new("hud_top")).anchor(egui::Align2::LEFT_TOP, [12.0, 12.0]).show(ctx, |ui| {
            egui::Frame::window(ui.style()).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new(format!("Coins: {}", self.coins)).size(20.0).strong().color(gold));
                    ui.separator();
                    ui.label(egui::RichText::new(format!("Farm {0}x{0}", self.size)).size(16.0));
                    ui.separator();
                    ui.label(format!("Harvested: {}", self.harvested));
                    ui.separator();
                    if ui.button("Shop (B)").clicked() { self.show_shop = !self.show_shop; }
                    if ui.button("Settings").clicked() { self.show_settings = !self.show_settings; }
                    if ui.button("Menu").clicked() { self.back_to_menu = true; }
                });
                let goal = if self.size < MAX { format!("Goal: grow your farm to {0}x{0}", MAX) }
                           else { "You built the full farm! Keep harvesting.".to_string() };
                ui.label(egui::RichText::new(goal).size(13.0).italics());
                ui.label(egui::RichText::new("Click plots to plant/harvest - WASD walk - Q/E rotate - scroll zoom - 1-4 pick seed")
                    .size(11.0).weak());
            });
        });

        // Seed hotbar
        egui::Area::new(egui::Id::new("hotbar")).anchor(egui::Align2::CENTER_BOTTOM, [0.0, -14.0]).show(ctx, |ui| {
            egui::Frame::window(ui.style()).show(ui, |ui| {
                ui.horizontal(|ui| {
                    for k in 0..4 {
                        let c = Crop::ALL[k];
                        let col = c.color();
                        let fill = egui::Color32::from_rgb((col.x * 150.0) as u8, (col.y * 150.0) as u8, (col.z * 150.0) as u8);
                        let text = egui::RichText::new(format!("{}  {}\nx{}", k + 1, c.name(), self.seeds[k]))
                            .size(15.0).color(egui::Color32::WHITE);
                        let mut btn = egui::Button::new(text).fill(fill).min_size(egui::vec2(120.0, 52.0));
                        if self.selected == k { btn = btn.stroke(egui::Stroke::new(3.0, egui::Color32::WHITE)); }
                        if ui.add(btn).clicked() { self.selected = k; }
                    }
                });
            });
        });

        // Shop
        let mut open = self.show_shop;
        egui::Window::new("Shop").open(&mut open).resizable(false).collapsible(false)
            .anchor(egui::Align2::RIGHT_TOP, [-12.0, 12.0]).show(ctx, |ui| {
                ui.heading("Seeds");
                egui::Grid::new("seed_grid").striped(true).show(ui, |ui| {
                    ui.strong("Crop"); ui.strong("Grows"); ui.strong("Sells"); ui.strong(""); ui.strong(""); ui.end_row();
                    for k in 0..4 {
                        let c = Crop::ALL[k];
                        let cost = c.seed_cost();
                        ui.label(c.name());
                        ui.label(format!("{:.0}s", c.grow()));
                        ui.label(format!("{}", c.sell()));
                        if ui.add_enabled(self.coins >= cost, egui::Button::new(format!("Buy 1 ({})", cost))).clicked() {
                            self.coins -= cost; self.seeds[k] += 1;
                        }
                        if ui.add_enabled(self.coins >= cost * 5, egui::Button::new(format!("x5 ({})", cost * 5))).clicked() {
                            self.coins -= cost * 5; self.seeds[k] += 5;
                        }
                        ui.end_row();
                    }
                });
                ui.separator();
                ui.heading("Upgrades");
                if self.size < MAX {
                    let cost = self.expand_cost();
                    let n = self.size + 1;
                    if ui.add_enabled(self.coins >= cost, egui::Button::new(format!("Expand farm to {0}x{0} ({1} coins)", n, cost))).clicked() {
                        self.coins -= cost;
                        self.size += 1;
                        let p = self.player + Vec3::new(0.0, 1.5, 0.0);
                        self.popup(p, format!("Farm expanded to {0}x{0}!", n), GOLD);
                    }
                    ui.label(egui::RichText::new("Glowing tiles show the new land").size(11.0).weak());
                } else {
                    ui.label("Farm fully expanded!");
                }
                if self.fertilizer < 5 {
                    let cost = self.fert_cost();
                    if ui.add_enabled(self.coins >= cost,
                        egui::Button::new(format!("Fertilizer lvl {} - crops grow 30% faster ({} coins)", self.fertilizer + 1, cost))).clicked() {
                        self.coins -= cost;
                        self.fertilizer += 1;
                    }
                } else {
                    ui.label("Fertilizer maxed!");
                }
            });
        self.show_shop = open;

        // Settings: character, camera, look
        let mut open = self.show_settings;
        egui::Window::new("Settings").open(&mut open).resizable(false).collapsible(false)
            .default_pos([20.0, 140.0]).show(ctx, |ui| {
                ui.heading("Character");
                ui.horizontal(|ui| {
                    for c in Character::ALL { ui.selectable_value(&mut self.character, c, c.name()); }
                });
                ui.separator();
                ui.heading("Camera");
                ui.horizontal(|ui| {
                    ui.selectable_value(&mut self.cam.projection, Projection::Isometric, "Isometric");
                    ui.selectable_value(&mut self.cam.projection, Projection::TopDown, "Top-down");
                    ui.selectable_value(&mut self.cam.projection, Projection::Perspective, "Third person");
                });
                ui.add(egui::Slider::new(&mut self.cam.ortho_size, 3.0..=20.0).text("zoom"));
                ui.separator();
                ui.heading("Look");
                ui.horizontal_wrapped(|ui| {
                    for name in PRESETS {
                        if ui.button(name).clicked() { self.scene.style = Style::preset(name); }
                    }
                });
                ui.add(egui::Slider::new(&mut self.scene.env.sun_elevation, -90.0..=270.0).text("time of day"));
                ui.checkbox(&mut self.scene.env.day_cycle, "day/night cycle");
                ui.separator();
                ui.heading("Performance");
                ui.checkbox(&mut self.auto_res, "auto quality");
                ui.add_enabled(!self.auto_res, egui::Slider::new(&mut self.render_scale, 1.0..=6.0).text("pixel size"));
                ui.label(format!("{:.0} FPS", self.fps));
            });
        self.show_settings = open;
    }
}
