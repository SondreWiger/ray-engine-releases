use crate::bvh::Bvh;
use crate::camera::Camera;
use crate::grid::Grid;
use crate::lighting::{lerp, PanelLight};
use crate::math::{Ray, Vec3};
use crate::physics::Body;
use crate::scene::Scene;
use crate::style::{self, GBuf, Shading};
use rayon::prelude::*;

const HIGHLIGHT: Vec3 = Vec3::new(1.0, 0.6, 0.1);
const BODY_ID: u32 = 0x4000_0000;
const PANEL_ID: u32 = u32::MAX - 1;

struct Surf {
    point: Vec3, normal: Vec3, color: Vec3, reflectivity: f32,
    checker: bool, emissive: f32, selected: bool, id: u32,
}

struct Ctx<'a> {
    scene: &'a Scene,
    bvh: &'a Bvh,
    grid: &'a Grid,
    selected: Option<usize>,
    shadows: bool,
    fog_offset: f32,
}

fn mul(a: Vec3, b: Vec3) -> Vec3 { Vec3::new(a.x * b.x, a.y * b.y, a.z * b.z) }

fn hash(p: Vec3, i: u32) -> f32 {
    let mut h = (p.x.to_bits() ^ p.y.to_bits().rotate_left(11) ^ p.z.to_bits().rotate_left(22))
        .wrapping_mul(0x9E37_79B9) ^ i.wrapping_mul(0x85EB_CA6B);
    h ^= h >> 16; h = h.wrapping_mul(0x7FEB_352D);
    h ^= h >> 15; h = h.wrapping_mul(0x846C_A68B);
    h ^= h >> 16;
    h as f32 / u32::MAX as f32
}

/// Renders the scene into `buf` (RGBA, w*h*4) using the scene's style settings.
pub fn render(scene: &Scene, cam: &Camera, buf: &mut [u8], w: usize, h: usize,
              selected: Option<usize>, bounces: u32, shadows: bool) {
    let st = &scene.style;
    let ps = st.pixel_size.max(1) as usize;
    let (iw, ih) = ((w / ps).max(1), (h / ps).max(1));

    let bvh = Bvh::build(&scene.objects);
    let grid = Grid::for_bodies(&scene.bodies, true);
    let fog_offset = if cam.is_ortho() {
        ((style::ground_target(cam) - cam.position).length() - 10.0).max(0.0)
    } else { 0.0 };
    let ctx = Ctx { scene, bvh: &bvh, grid: &grid, selected, shadows, fog_offset };
    let exposure = scene.env.exposure;

    let samples: Vec<(Vec3, f32, Vec3, u32)> = (0..iw * ih).into_par_iter().map(|i| {
        let (x, y) = (i % iw, i / iw);
        let (c, d, n, id) = shade(&ctx, &cam.ray_for_pixel(x, y, iw, ih), bounces);
        (c * exposure, d, n, id)
    }).collect();

    let mut g = GBuf::new(iw * ih);
    for (i, (c, d, n, id)) in samples.into_iter().enumerate() {
        g.color[i] = c; g.depth[i] = d; g.normal[i] = n; g.id[i] = id;
    }

    if ps == 1 && iw == w && ih == h {
        style::finish(st, &g, w, h, buf);
        return;
    }
    // Pixel-art mode: post-process at low resolution, then scale up with hard edges
    let mut small = vec![0u8; iw * ih * 4];
    style::finish(st, &g, iw, ih, &mut small);
    buf.par_chunks_mut(w * 4).enumerate().for_each(|(y, row)| {
        let sy = (y / ps).min(ih - 1);
        for x in 0..w {
            let sx = (x / ps).min(iw - 1);
            let s = (sy * iw + sx) * 4;
            row[x * 4..x * 4 + 4].copy_from_slice(&small[s..s + 4]);
        }
    });
}

fn hit_sphere(ray: &Ray, c: Vec3, r: f32, t_min: f32, t_max: f32) -> Option<f32> {
    let oc = ray.origin - c;
    let b = oc.dot(ray.dir);
    let disc = b * b - (oc.dot(oc) - r * r);
    if disc < 0.0 { return None; }
    let sq = disc.sqrt();
    let mut t = -b - sq;
    if t < t_min { t = -b + sq; }
    if t < t_min || t > t_max { None } else { Some(t) }
}

fn grid_hit(g: &Grid, bodies: &[Body], ray: &Ray, t_min: f32, t_max: f32) -> Option<(f32, usize)> {
    if bodies.is_empty() { return None; }
    let gmax = g.max();
    let (mut t0, mut t1) = (t_min, t_max);
    for (o, d, lo, hi) in [(ray.origin.x, ray.dir.x, g.min.x, gmax.x),
                           (ray.origin.y, ray.dir.y, g.min.y, gmax.y),
                           (ray.origin.z, ray.dir.z, g.min.z, gmax.z)] {
        let inv = 1.0 / d;
        let (mut a, mut b) = ((lo - o) * inv, (hi - o) * inv);
        if a > b { std::mem::swap(&mut a, &mut b); }
        t0 = t0.max(a);
        t1 = t1.min(b);
        if t0 > t1 { return None; }
    }
    let c = g.coord(ray.at(t0));
    let mut cell = [c[0] as i32, c[1] as i32, c[2] as i32];
    let dir = [ray.dir.x, ray.dir.y, ray.dir.z];
    let org = [ray.origin.x, ray.origin.y, ray.origin.z];
    let mn = [g.min.x, g.min.y, g.min.z];
    let mut step = [0i32; 3];
    let mut t_next = [f32::INFINITY; 3];
    let mut t_delta = [f32::INFINITY; 3];
    for a in 0..3 {
        if dir[a] > 0.0 {
            step[a] = 1;
            t_next[a] = (mn[a] + (cell[a] + 1) as f32 * g.cell - org[a]) / dir[a];
            t_delta[a] = g.cell / dir[a];
        } else if dir[a] < 0.0 {
            step[a] = -1;
            t_next[a] = (mn[a] + cell[a] as f32 * g.cell - org[a]) / dir[a];
            t_delta[a] = -g.cell / dir[a];
        }
    }
    let mut best = t_max;
    let mut hit = None;
    loop {
        let idx = g.index([cell[0] as usize, cell[1] as usize, cell[2] as usize]);
        for &j in g.cell_items(idx) {
            let b = &bodies[j as usize];
            if let Some(t) = hit_sphere(ray, b.pos, b.radius, t_min, best) {
                best = t;
                hit = Some((t, j as usize));
            }
        }
        let exit = t_next[0].min(t_next[1]).min(t_next[2]);
        if hit.is_some() && best <= exit { return hit; }
        if exit > t1 { break; }
        let a = if t_next[0] < t_next[1] {
            if t_next[0] < t_next[2] { 0 } else { 2 }
        } else if t_next[1] < t_next[2] { 1 } else { 2 };
        cell[a] += step[a];
        if cell[a] < 0 || cell[a] >= g.dims[a] as i32 { break; }
        t_next[a] += t_delta[a];
    }
    hit
}

fn closest(c: &Ctx, ray: &Ray) -> Option<Surf> {
    let mut best = f32::MAX;
    let mut surf = None;
    if let Some(h) = c.bvh.intersect(&c.scene.objects, ray, 1e-3, f32::MAX) {
        best = (h.point - ray.origin).dot(ray.dir);
        let m = h.material;
        surf = Some(Surf { point: h.point, normal: h.normal, color: m.color, reflectivity: m.reflectivity,
            checker: m.checker, emissive: m.emissive, selected: c.selected == Some(h.index), id: h.index as u32 });
    }
    if let Some((t, j)) = grid_hit(c.grid, &c.scene.bodies, ray, 1e-3, best) {
        let b = &c.scene.bodies[j];
        let p = ray.at(t);
        surf = Some(Surf { point: p, normal: (p - b.pos) * (1.0 / b.radius), color: b.color, reflectivity: 0.0,
            checker: false, emissive: 0.0, selected: false, id: BODY_ID + j as u32 });
    }
    surf
}

fn occluded(c: &Ctx, ray: &Ray, dist: f32) -> bool {
    c.bvh.any_hit(&c.scene.objects, ray, 1e-3, dist)
        || grid_hit(c.grid, &c.scene.bodies, ray, 1e-3, dist).is_some()
}

fn panel_hit(p: &PanelLight, ray: &Ray, t_max: f32) -> bool {
    let (n, u, v) = p.basis();
    let denom = n.dot(ray.dir);
    if denom.abs() < 1e-6 || (!p.two_sided && denom > 0.0) { return false; }
    let t = (p.center - ray.origin).dot(n) / denom;
    if t < 1e-3 || t > t_max { return false; }
    let q = ray.at(t) - p.center;
    q.dot(u).abs() <= p.width * 0.5 && q.dot(v).abs() <= p.height * 0.5
}

fn panel_light(c: &Ctx, p: &PanelLight, point: Vec3, n: Vec3) -> Vec3 {
    let st = &c.scene.style;
    let (pn, u, v) = p.basis();
    let k = c.scene.env.panel_samples.max(1);
    let side = (k as f32).sqrt().ceil() as u32;
    let area = p.width * p.height;
    let origin = point + n * 1e-3;
    let mut sum = 0.0;
    for i in 0..k {
        let su = ((i % side) as f32 + hash(point, i * 2)) / side as f32 - 0.5;
        let sv = ((i / side) as f32 + hash(point, i * 2 + 1)) / side as f32 - 0.5;
        let q = p.center + u * (su * p.width) + v * (sv * p.height);
        let d = q - point;
        let dist2 = d.dot(d);
        let dist = dist2.sqrt();
        let l = d * (1.0 / dist);
        let ndl = n.dot(l);
        if ndl <= 0.0 { continue; }
        let cl = -l.dot(pn);
        let cl = if p.two_sided { cl.abs() } else { cl };
        if cl <= 0.0 { continue; }
        if c.shadows && occluded(c, &Ray { origin, dir: l }, dist - 1e-2) { continue; }
        sum += st.diffuse(ndl) * cl * area / (dist2 + area);
    }
    p.color * (p.intensity * sum / k as f32)
}

fn ambient_occlusion(c: &Ctx, point: Vec3, n: Vec3) -> f32 {
    let env = &c.scene.env;
    if env.ao_samples == 0 || env.ao_strength <= 0.0 { return 1.0; }
    let mut hits = 0;
    for i in 0..env.ao_samples {
        let r = Vec3::new(hash(point, 100 + i * 3) * 2.0 - 1.0,
                          hash(point, 101 + i * 3) * 2.0 - 1.0,
                          hash(point, 102 + i * 3) * 2.0 - 1.0);
        let mut d = r + n;
        if d.length() < 1e-3 { d = n; }
        if occluded(c, &Ray { origin: point + n * 1e-3, dir: d.normalize() }, env.ao_radius) { hits += 1; }
    }
    1.0 - env.ao_strength * hits as f32 / env.ao_samples as f32
}

/// All lighting for a surface, using the style's shading model
fn lit(c: &Ctx, ray: &Ray, s: &Surf, base: Vec3) -> Vec3 {
    let env = &c.scene.env;
    let st = &c.scene.style;
    let n = s.normal;
    let origin = s.point + n * 1e-3;
    let phong = |l: Vec3| (-l).reflect(n).dot(-ray.dir).max(0.0).powf(32.0);
    let white = Vec3::new(1.0, 1.0, 1.0);

    let mut light = env.ambient_at(n) * ambient_occlusion(c, s.point, n);
    let mut spec = Vec3::default();

    for l in &c.scene.lights {
        let to = l.position - s.point;
        let dist = to.length();
        let dir = to * (1.0 / dist);
        let d = st.diffuse(n.dot(dir));
        if d <= 0.0 { continue; }
        if c.shadows && occluded(c, &Ray { origin, dir }, dist) { continue; }
        let att = l.intensity / (1.0 + 0.02 * dist * dist);
        light = light + white * (d * att);
        spec = spec + white * (st.spec(phong(dir)) * att);
    }

    if env.sun_on {
        let vis = env.sun_visibility();
        let dir = env.sun_dir();
        let d = st.diffuse(n.dot(dir));
        if vis > 0.0 && d > 0.0 && !(c.shadows && occluded(c, &Ray { origin, dir }, f32::MAX)) {
            let s_int = env.sun_intensity * vis;
            light = light + env.sun_color * (d * s_int);
            spec = spec + env.sun_color * (st.spec(phong(dir)) * s_int);
        }
    }

    for p in &env.panels {
        light = light + panel_light(c, p, s.point, n);
    }

    mul(base, light) + spec * 0.5
}

/// Returns (colour, depth, normal, object id) for one ray
fn shade(c: &Ctx, ray: &Ray, depth: u32) -> (Vec3, f32, Vec3, u32) {
    let env = &c.scene.env;
    let st = &c.scene.style;
    let surf = closest(c, ray);
    let surf_t = surf.as_ref().map(|s| (s.point - ray.origin).dot(ray.dir)).unwrap_or(f32::MAX);

    for p in &env.panels {
        if panel_hit(p, ray, surf_t) {
            return (p.color * (0.6 + 0.4 * p.intensity.min(3.0)), surf_t.min(1e6), -p.normal, PANEL_ID);
        }
    }
    let Some(s) = surf else {
        return (env.sky(ray.dir, true), f32::MAX, Vec3::default(), u32::MAX);
    };

    let n = s.normal;
    if s.selected && 1.0 - n.dot(-ray.dir).abs() > 0.8 { return (HIGHLIGHT, surf_t, n, s.id); }

    let mut base = s.color;
    if s.checker {
        let k = (s.point.x.floor() + s.point.z.floor()) as i32;
        if k.rem_euclid(2) == 0 { base = base * 0.3; }
    }

    let mut color = if st.shading == Shading::Unlit {
        base * (0.8 + 0.2 * (n.y * 0.5 + 0.5))
    } else {
        lit(c, ray, &s, base)
    };
    color = color + base * (s.emissive * 2.0);

    if st.rim > 0.0 {
        let r = (1.0 - n.dot(-ray.dir).max(0.0)).powf(3.0) * st.rim;
        color = color + Vec3::new(1.0, 0.97, 0.9) * r;
    }

    if s.reflectivity > 0.0 && depth > 0 {
        let refl = Ray { origin: s.point + n * 1e-3, dir: ray.dir.reflect(n).normalize() };
        color = color * (1.0 - s.reflectivity) + shade(c, &refl, depth - 1).0 * s.reflectivity;
    }
    if s.selected { color = color * 0.8 + HIGHLIGHT * 0.2; }

    if st.fog > 0.0 {
        let d = (surf_t - c.fog_offset).max(0.0);
        let f = 1.0 - (-st.fog * d).exp();
        let fc = if st.fog_from_sky { env.sky(ray.dir, false) } else { st.fog_color };
        color = lerp(color, fc, f);
    }
    (color, surf_t, n, s.id)
}
