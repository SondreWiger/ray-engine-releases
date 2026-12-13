// Baked lighting: light per surface computed once (soft shadows, AO, one bounce),
// saved next to the scene as <scene>.lightmap.bin, then a fast renderer that just looks it up.
use crate::camera::Camera;
use crate::math::{Ray, Vec3};
use crate::scene::{Light, Object, Scene, Shape};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

#[derive(Clone, Serialize, Deserialize, PartialEq)]
pub struct BakeSettings {
    pub sun_azimuth: f32,
    pub sun_elevation: f32,
    pub sun_strength: f32,
    pub sun_color: [f32; 3],
    pub sky_color: [f32; 3],
    pub ambient: f32,
    pub point_strength: f32,
    pub texel: f32,
    pub plane_extent: f32,
    pub quality: u32,
    pub bounce: f32,
    pub exposure: f32,
}

impl Default for BakeSettings {
    fn default() -> Self {
        Self {
            sun_azimuth: 35.0, sun_elevation: 50.0, sun_strength: 1.0, sun_color: [1.0, 0.95, 0.85],
            sky_color: [0.55, 0.7, 1.0], ambient: 0.35, point_strength: 3.0,
            texel: 0.2, plane_extent: 30.0, quality: 2, bounce: 0.5, exposure: 1.3,
        }
    }
}

#[derive(Clone, Serialize, Deserialize)]
pub struct ObjMap {
    pub name: String,
    pub key: String,
    pub w: usize,
    pub h: usize,
    pub faces: usize,
    #[serde(skip)]
    pub data: Vec<[f32; 3]>,
}

#[derive(Clone, Serialize, Deserialize, Default)]
pub struct Lightmaps {
    pub settings: BakeSettings,
    pub maps: Vec<Option<ObjMap>>,
}

// ---------- small helpers ----------

fn v3(a: [f32; 3]) -> Vec3 { Vec3::new(a[0], a[1], a[2]) }
fn mul(a: Vec3, b: Vec3) -> Vec3 { Vec3::new(a.x * b.x, a.y * b.y, a.z * b.z) }
fn comp(v: Vec3, k: usize) -> f32 { match k { 0 => v.x, 1 => v.y, _ => v.z } }
fn set(v: &mut Vec3, k: usize, x: f32) { match k { 0 => v.x = x, 1 => v.y = x, _ => v.z = x } }

fn rnd(s: &mut u32) -> f32 {
    *s ^= *s << 13;
    *s ^= *s >> 17;
    *s ^= *s << 5;
    (*s as f32) / (u32::MAX as f32)
}

fn rand_vec(s: &mut u32) -> Vec3 {
    Vec3::new(rnd(s) * 2.0 - 1.0, rnd(s) * 2.0 - 1.0, rnd(s) * 2.0 - 1.0)
}

fn basis(n: Vec3) -> (Vec3, Vec3) {
    let a = if n.y.abs() < 0.9 { Vec3::new(0.0, 1.0, 0.0) } else { Vec3::new(1.0, 0.0, 0.0) };
    let t = n.cross(a).normalize();
    (t, n.cross(t))
}

fn cosine_dir(n: Vec3, s: &mut u32) -> Vec3 {
    let (t, b) = basis(n);
    let (r1, r2) = (rnd(s), rnd(s));
    let phi = std::f32::consts::TAU * r1;
    let r = r2.sqrt();
    (t * (r * phi.cos()) + b * (r * phi.sin()) + n * (1.0 - r2).sqrt()).normalize()
}

pub fn shape_key(o: &Object) -> String { serde_json::to_string(&(&o.shape, o.rotation)).unwrap_or_default() }

fn sun_dir(s: &BakeSettings) -> Vec3 {
    let (az, el) = (s.sun_azimuth.to_radians(), s.sun_elevation.to_radians());
    Vec3::new(el.cos() * az.sin(), el.sin(), -el.cos() * az.cos()).normalize()
}

fn visible(scene: &Scene, from: Vec3, dir: Vec3, dist: f32) -> bool {
    scene.intersect(&Ray { origin: from, dir }, 1e-3, dist).is_none()
}

// ---------- lighting ----------

fn direct(scene: &Scene, s: &BakeSettings, lights: &[Light], p: Vec3, n: Vec3, samples: u32, rng: &mut u32) -> Vec3 {
    let o = p + n * 0.002;
    let mut c = Vec3::default();
    let sd = sun_dir(s);
    let ndl = n.dot(sd);
    if ndl > 0.0 && s.sun_strength > 0.0 {
        let mut vis = 0.0;
        for _ in 0..samples {
            let j = (sd + rand_vec(rng) * 0.03).normalize();
            if visible(scene, o, j, 1e4) { vis += 1.0; }
        }
        c = c + v3(s.sun_color) * (s.sun_strength * ndl * vis / samples as f32);
    }
    for l in lights {
        let to = l.position - o;
        let d = to.length();
        if d < 1e-3 { continue; }
        let ndl = n.dot(to * (1.0 / d));
        if ndl <= 0.0 { continue; }
        let mut vis = 0.0;
        for _ in 0..samples {
            let t2 = (l.position + rand_vec(rng) * 0.15) - o;
            let dd = t2.length();
            if visible(scene, o, t2 * (1.0 / dd), dd - 0.01) { vis += 1.0; }
        }
        let k = l.intensity * s.point_strength * ndl / (1.0 + 0.15 * d * d) * vis / samples as f32;
        c = c + Vec3::new(1.0, 0.95, 0.85) * k;
    }
    c
}

fn sky_light(s: &BakeSettings, n: Vec3) -> Vec3 {
    v3(s.sky_color) * (s.ambient * (0.65 + 0.35 * n.y))
}

fn ambient_ao(scene: &Scene, s: &BakeSettings, p: Vec3, n: Vec3, samples: u32, rng: &mut u32) -> Vec3 {
    let o = p + n * 0.002;
    let mut open = 0.0;
    for _ in 0..samples {
        if visible(scene, o, cosine_dir(n, rng), 4.0) { open += 1.0; }
    }
    sky_light(s, n) * (open / samples as f32)
}

fn bounce(scene: &Scene, s: &BakeSettings, lights: &[Light], p: Vec3, n: Vec3, samples: u32, rng: &mut u32) -> Vec3 {
    if s.bounce <= 0.0 { return Vec3::default(); }
    let o = p + n * 0.002;
    let mut acc = Vec3::default();
    for _ in 0..samples {
        let ray = Ray { origin: o, dir: cosine_dir(n, rng) };
        if let Some(h) = scene.intersect(&ray, 1e-3, 20.0) {
            let lit = direct(scene, s, lights, h.point, h.normal, 1, rng) + sky_light(s, h.normal);
            acc = acc + mul(h.material.color, lit);
        }
    }
    acc * (s.bounce / samples as f32)
}

// ---------- surface layout of the light textures ----------

fn dims(o: &Object, s: &BakeSettings) -> (usize, usize, usize) {
    let tex = s.texel.max(0.02);
    match &o.shape {
        Shape::Plane { .. } => { let r = ((2.0 * s.plane_extent) / tex).clamp(16.0, 512.0) as usize; (r, r, 1) }
        Shape::Cuboid { size, .. } => {
            let m = size.x.max(size.y).max(size.z);
            let r = (m / tex).clamp(4.0, 128.0) as usize;
            (r, r, 6)
        }
        Shape::Sphere { radius, .. } => {
            let w = (std::f32::consts::TAU * radius / tex).clamp(8.0, 128.0) as usize;
            (w, (w / 2).max(4), 1)
        }
    }
}

fn other_axes(axis: usize) -> (usize, usize) {
    match axis { 0 => (1, 2), 1 => (0, 2), _ => (0, 1) }
}

fn texel_point(o: &Object, s: &BakeSettings, face: usize, x: usize, y: usize, w: usize, h: usize) -> (Vec3, Vec3) {
    let (u, v) = ((x as f32 + 0.5) / w as f32, (y as f32 + 0.5) / h as f32);
    match &o.shape {
        Shape::Plane { point, normal, .. } => {
            let n = normal.normalize();
            let (t, b) = basis(n);
            let e = s.plane_extent;
            (*point + t * ((u * 2.0 - 1.0) * e) + b * ((v * 2.0 - 1.0) * e), n)
        }
        Shape::Cuboid { center, size, .. } => {
            let axis = face / 2;
            let sign = if face % 2 == 0 { 1.0 } else { -1.0 };
            let half = *size * 0.5;
            let (a1, a2) = other_axes(axis);
            let mut local = Vec3::default();
            set(&mut local, axis, sign * comp(half, axis));
            set(&mut local, a1, (u * 2.0 - 1.0) * comp(half, a1));
            set(&mut local, a2, (v * 2.0 - 1.0) * comp(half, a2));
            let mut n = Vec3::default();
            set(&mut n, axis, sign);
            (*center + local, n)
        }
        Shape::Sphere { center, radius, .. } => {
            let phi = (u - 0.5) * std::f32::consts::TAU;
            let theta = v * std::f32::consts::PI;
            let d = Vec3::new(theta.sin() * phi.cos(), theta.cos(), theta.sin() * phi.sin());
            (*center + d * *radius, d)
        }
    }
}

fn sample(m: &ObjMap, face: usize, u: f32, v: f32) -> Vec3 {
    let fx = (u.clamp(0.0, 1.0) * m.w as f32 - 0.5).max(0.0);
    let fy = (v.clamp(0.0, 1.0) * m.h as f32 - 0.5).max(0.0);
    let (x0, y0) = ((fx as usize).min(m.w - 1), (fy as usize).min(m.h - 1));
    let (x1, y1) = ((x0 + 1).min(m.w - 1), (y0 + 1).min(m.h - 1));
    let (tx, ty) = (fx - x0 as f32, fy - y0 as f32);
    let at = |x: usize, y: usize| v3(m.data.get(face * m.w * m.h + y * m.w + x).copied().unwrap_or([0.0; 3]));
    let top = at(x0, y0) * (1.0 - tx) + at(x1, y0) * tx;
    let bot = at(x0, y1) * (1.0 - tx) + at(x1, y1) * tx;
    top * (1.0 - ty) + bot * ty
}

fn lookup(o: &Object, m: &ObjMap, s: &BakeSettings, p: Vec3) -> Vec3 {
    match &o.shape {
        Shape::Plane { point, normal, .. } => {
            let n = normal.normalize();
            let (t, b) = basis(n);
            let rel = p - *point;
            let e = s.plane_extent;
            sample(m, 0, (rel.dot(t) / e + 1.0) * 0.5, (rel.dot(b) / e + 1.0) * 0.5)
        }
        Shape::Cuboid { center, size, .. } => {
            let local = p - *center;
            let half = *size * 0.5;
            let mut axis = 0;
            let mut best = -1.0;
            for k in 0..3 {
                let r = comp(local, k).abs() / comp(half, k).max(1e-4);
                if r > best { best = r; axis = k; }
            }
            let face = axis * 2 + if comp(local, axis) >= 0.0 { 0 } else { 1 };
            let (a1, a2) = other_axes(axis);
            let u = (comp(local, a1) / comp(half, a1).max(1e-4) + 1.0) * 0.5;
            let v = (comp(local, a2) / comp(half, a2).max(1e-4) + 1.0) * 0.5;
            sample(m, face, u, v)
        }
        Shape::Sphere { center, .. } => {
            let d = (p - *center).normalize();
            let u = d.z.atan2(d.x) / std::f32::consts::TAU + 0.5;
            let v = d.y.clamp(-1.0, 1.0).acos() / std::f32::consts::PI;
            sample(m, 0, u, v)
        }
    }
}

// ---------- baking ----------

pub fn bake(scene: &Scene, s: &BakeSettings, done: &AtomicUsize, total: &AtomicUsize) -> Lightmaps {
    let lights = scene.lights.clone();
    let q = s.quality.clamp(1, 6);
    total.store(scene.objects.iter().filter(|o| !o.rotated()).map(|o| { let (w, h, f) = dims(o, s); w * h * f }).sum(), Ordering::Relaxed);
    let maps = scene.objects.iter().map(|o| { if o.rotated() { return None; }
        let (w, h, f) = dims(o, s);
        let data: Vec<[f32; 3]> = (0..w * h * f).into_par_iter().map(|i| {
            let face = i / (w * h);
            let r = i % (w * h);
            let (p, n) = texel_point(o, s, face, r % w, r / w, w, h);
            let mut rng = (i as u32).wrapping_mul(2_654_435_761) ^ 0x9E37_79B9 | 1;
            let c = direct(scene, s, &lights, p, n, 2 * q, &mut rng)
                + ambient_ao(scene, s, p, n, 8 * q, &mut rng)
                + bounce(scene, s, &lights, p, n, 4 * q, &mut rng);
            done.fetch_add(1, Ordering::Relaxed);
            [c.x, c.y, c.z]
        }).collect();
        Some(ObjMap { name: o.name.clone(), key: shape_key(o), w, h, faces: f, data })
    }).collect();
    Lightmaps { settings: s.clone(), maps }
}

// ---------- save / load ----------

pub fn path_beside(scene: &Path) -> PathBuf { scene.with_extension("lightmap.bin") }

pub fn save(lm: &Lightmaps, scene: &Path) -> std::io::Result<()> {
    let meta = serde_json::to_vec(lm).map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e))?;
    let mut out = Vec::with_capacity(meta.len() + 1024);
    out.extend_from_slice(b"RLM1");
    out.extend_from_slice(&(meta.len() as u32).to_le_bytes());
    out.extend_from_slice(&meta);
    for m in lm.maps.iter().flatten() {
        for t in &m.data { for c in t { out.extend_from_slice(&c.to_le_bytes()); } }
    }
    std::fs::write(path_beside(scene), out)
}

pub fn load(scene: &Path) -> Option<Lightmaps> {
    let bytes = std::fs::read(path_beside(scene)).ok()?;
    if bytes.len() < 8 || &bytes[0..4] != b"RLM1" { return None; }
    let len = u32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]) as usize;
    let mut lm: Lightmaps = serde_json::from_slice(bytes.get(8..8 + len)?).ok()?;
    let mut floats = bytes[8 + len..].chunks_exact(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]]));
    for m in lm.maps.iter_mut().flatten() {
        let n = m.w * m.h * m.faces;
        m.data = (0..n).map(|_| [floats.next().unwrap_or(0.0), floats.next().unwrap_or(0.0), floats.next().unwrap_or(0.0)]).collect();
    }
    Some(lm)
}

/// Objects whose bake is missing or out of date (moved, resized, renamed)
pub fn changed(scene: &Scene, lm: &Lightmaps) -> usize {
    scene.objects.iter().enumerate().filter(|(i, o)| {
        !lm.maps.get(*i).and_then(|m| m.as_ref()).map(|m| m.name == o.name && m.key == shape_key(o)).unwrap_or(false)
    }).count()
}

// ---------- fast baked renderer ----------

fn sky(s: &BakeSettings, d: Vec3) -> Vec3 {
    if d.y < 0.0 { return Vec3::new(0.12, 0.12, 0.13); }
    let t = d.y.sqrt();
    let horizon = Vec3::new(0.85, 0.88, 0.92);
    let mut c = horizon * (1.0 - t) + v3(s.sky_color) * t;
    if d.dot(sun_dir(s)) > 0.9995 { c = c + v3(s.sun_color) * 3.0; }
    c
}

fn shade(scene: &Scene, s: &BakeSettings, valid: &[Option<&ObjMap>], ray: &Ray, depth: u32, rng: &mut u32) -> Vec3 {
    let Some(hit) = scene.intersect(ray, 1e-3, 1e5) else { return sky(s, ray.dir); };
    let mut alb = hit.material.color;
    if hit.material.checker {
        let k = ((hit.point.x.floor() + hit.point.z.floor()) as i64).rem_euclid(2);
        if k == 0 { alb = alb * 0.6; }
    }
    let baked = valid.get(hit.index).copied().flatten();
    let irr = match (baked, scene.objects.get(hit.index)) {
        (Some(m), Some(o)) => lookup(o, m, s, hit.point),
        _ => direct(scene, s, &scene.lights, hit.point, hit.normal, 1, rng) + sky_light(s, hit.normal),
    };
    let mut c = mul(alb, irr) + alb * hit.material.emissive;
    let refl = hit.material.reflectivity;
    if refl > 0.01 && depth > 0 {
        let r = Ray { origin: hit.point + hit.normal * 0.002, dir: ray.dir.reflect(hit.normal) };
        c = c * (1.0 - refl) + shade(scene, s, valid, &r, depth - 1, rng) * refl;
    }
    c
}

pub fn render(scene: &Scene, cam: &Camera, lm: &Lightmaps, buf: &mut [u8], w: usize, h: usize) {
    let s = &lm.settings;
    let valid: Vec<Option<&ObjMap>> = scene.objects.iter().enumerate().map(|(i, o)| {
        lm.maps.get(i).and_then(|m| m.as_ref()).filter(|m| m.name == o.name && m.key == shape_key(o))
    }).collect();
    let tone = |x: f32| ((1.0 - (-x * s.exposure).exp()) * 255.0).clamp(0.0, 255.0) as u8;
    buf.par_chunks_mut(w * 4).enumerate().for_each(|(y, row)| {
        let mut rng = (y as u32).wrapping_mul(7919) | 1;
        for x in 0..w.min(row.len() / 4) {
            let ray = cam.ray_for_pixel(x, y, w, h);
            let c = shade(scene, s, &valid, &ray, 2, &mut rng);
            row[x * 4..x * 4 + 4].copy_from_slice(&[tone(c.x), tone(c.y), tone(c.z), 255]);
        }
    });
}
