use crate::grid::Grid;
use crate::math::Vec3;
use crate::scene::{Scene, Shape};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Serialize, Deserialize)]
pub struct Body { pub pos: Vec3, pub vel: Vec3, pub radius: f32, pub inv_mass: f32, pub color: Vec3 }

pub struct Settings {
    pub gravity: f32, pub substeps: u32, pub iterations: u32,
    pub friction: f32, pub bounce: f32, pub damping: f32, pub arena: f32,
}

impl Default for Settings {
    fn default() -> Self {
        Self { gravity: 9.81, substeps: 4, iterations: 2, friction: 3.0, bounce: 0.3, damping: 0.05, arena: 30.0 }
    }
}

pub fn rand(seed: &mut u32) -> f32 {
    let mut x = *seed;
    x ^= x << 13; x ^= x >> 17; x ^= x << 5;
    *seed = x;
    x as f32 / u32::MAX as f32
}

pub fn random_color(seed: &mut u32) -> Vec3 {
    Vec3::new(0.2 + 0.8 * rand(seed), 0.2 + 0.8 * rand(seed), 0.2 + 0.8 * rand(seed))
}

pub fn new_body(pos: Vec3, vel: Vec3, radius: f32, seed: &mut u32) -> Body {
    Body { pos, vel, radius, inv_mass: 1.0 / (8.0 * radius.powi(3)), color: random_color(seed) }
}

pub fn spawn_block(bodies: &mut Vec<Body>, base: Vec3, count: usize, radius: f32, spacing: f32, seed: &mut u32) {
    let side = ((count as f32).cbrt().ceil() as usize).max(1);
    let sp = radius * spacing;
    let half = (side as f32 - 1.0) * sp * 0.5;
    bodies.reserve(count);
    let (mut n, mut y) = (0, 0);
    while n < count {
        for z in 0..side {
            for x in 0..side {
                if n == count { break; }
                let j = Vec3::new(rand(seed) - 0.5, 0.0, rand(seed) - 0.5) * (radius * 0.1);
                let pos = base + Vec3::new(x as f32 * sp - half, radius + y as f32 * sp, z as f32 * sp - half) + j;
                bodies.push(new_body(pos, Vec3::default(), radius, seed));
                n += 1;
            }
        }
        y += 1;
    }
}

pub fn step(scene: &mut Scene, s: &Settings, player: Option<(Vec3, f32)>, dt: f32) {
    scene.bodies.retain(|b| b.pos.y > -100.0 && b.pos.x.is_finite() && b.pos.y.is_finite() && b.pos.z.is_finite());
    let dt = dt.min(1.0 / 30.0);
    if scene.bodies.is_empty() || dt <= 0.0 { return; }

    let mut spheres: Vec<(Vec3, f32)> = scene.objects.iter()
        .filter(|o| o.active && !o.collectible)
        .filter_map(|o| match o.shape { Shape::Sphere { center, radius } => Some((center, radius)), _ => None })
        .collect();
    spheres.extend(player);
    let planes: Vec<(Vec3, Vec3)> = scene.objects.iter()
        .filter(|o| o.active)
        .filter_map(|o| match o.shape { Shape::Plane { point, normal } => Some((point, normal)), _ => None })
        .collect();

    let substeps = s.substeps.max(1);
    let h = dt / substeps as f32;
    let bodies = &mut scene.bodies;

    for _ in 0..substeps {
        let prev: Vec<Vec3> = bodies.par_iter_mut().map(|b| {
            let p = b.pos;
            b.vel.y -= s.gravity * h;
            b.vel = b.vel * (1.0 - s.damping * h).max(0.0);
            b.pos = b.pos + b.vel * h;
            p
        }).collect();

        for _ in 0..s.iterations.max(1) {
            let grid = Grid::for_bodies(&bodies[..], false);
            let bs: &[Body] = &bodies[..];
            let corr: Vec<Vec3> = (0..bs.len()).into_par_iter().map(|i| solve_body(i, bs, &grid)).collect();
            bodies.par_iter_mut().zip(corr.par_iter()).for_each(|(b, c)| {
                b.pos = b.pos + *c * 0.8;
                resolve_static(b, &spheres, &planes, s.arena);
            });
        }

        bodies.par_iter_mut().zip(prev.par_iter()).for_each(|(b, &p)| {
            let contact = resolve_static(b, &spheres, &planes, s.arena);
            let mut v = (b.pos - p) * (1.0 / h);
            if let Some(n) = contact {
                let vn = v.dot(n);
                let vt = v - n * vn;
                let impact = b.vel.dot(n);
                let vn = if impact < -2.0 { -impact * s.bounce } else { vn };
                v = vt * (1.0 - s.friction * h).max(0.0) + n * vn;
            }
            b.vel = v;
        });
    }
}

fn solve_body(i: usize, bs: &[Body], g: &Grid) -> Vec3 {
    let b = bs[i];
    let c = g.coord(b.pos);
    let mut d = Vec3::default();
    for z in c[2].saturating_sub(1)..=(c[2] + 1).min(g.dims[2] - 1) {
        for y in c[1].saturating_sub(1)..=(c[1] + 1).min(g.dims[1] - 1) {
            for x in c[0].saturating_sub(1)..=(c[0] + 1).min(g.dims[0] - 1) {
                for &j in g.cell_items(g.index([x, y, z])) {
                    let j = j as usize;
                    if j == i { continue; }
                    let o = &bs[j];
                    let delta = b.pos - o.pos;
                    let d2 = delta.dot(delta);
                    let min = b.radius + o.radius;
                    if d2 < min * min && d2 > 1e-12 {
                        let dist = d2.sqrt();
                        let w = b.inv_mass / (b.inv_mass + o.inv_mass);
                        d = d + delta * ((min - dist) / dist * w);
                    }
                }
            }
        }
    }
    d
}

fn resolve_static(b: &mut Body, spheres: &[(Vec3, f32)], planes: &[(Vec3, Vec3)], arena: f32) -> Option<Vec3> {
    let mut contact = None;
    for &(c, r) in spheres {
        let d = b.pos - c;
        let min = r + b.radius;
        let d2 = d.dot(d);
        if d2 < min * min && d2 > 1e-12 {
            let n = d * (1.0 / d2.sqrt());
            b.pos = c + n * min;
            contact = Some(n);
        }
    }
    for &(p, n) in planes {
        let pen = (b.pos - p).dot(n) - b.radius;
        if pen < 0.0 { b.pos = b.pos - n * pen; contact = Some(n); }
    }
    let lim = arena - b.radius;
    if b.pos.x.abs() > lim {
        contact = Some(Vec3::new(-b.pos.x.signum(), 0.0, 0.0));
        b.pos.x = b.pos.x.clamp(-lim, lim);
    }
    if b.pos.z.abs() > lim {
        contact = Some(Vec3::new(0.0, 0.0, -b.pos.z.signum()));
        b.pos.z = b.pos.z.clamp(-lim, lim);
    }
    contact
}
