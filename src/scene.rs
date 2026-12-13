use crate::math::{Ray, Vec3};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Serialize, Deserialize)]
pub struct Material {
    pub color: Vec3,
    pub reflectivity: f32,
    pub checker: bool,
    #[serde(default)] pub emissive: f32, // glows by itself (lanterns, sparkles, UI markers)
}

impl Material {
    pub fn color(color: Vec3) -> Self { Self { color, reflectivity: 0.0, checker: false, emissive: 0.0 } }
}

#[derive(Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub enum Behavior {
    #[default]
    None,
    Bob { height: f32, speed: f32 },
    Orbit { radius: f32, speed: f32 },
}

#[derive(Clone, Serialize, Deserialize)]
pub enum Shape {
    Sphere { center: Vec3, radius: f32 },
    Plane { point: Vec3, normal: Vec3 },
    Cuboid { center: Vec3, size: Vec3 }, // axis-aligned box, size = full width/height/depth
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Object {
    pub name: String,
    pub shape: Shape,
    pub material: Material,
    #[serde(default)] pub behavior: Behavior,
    #[serde(default)] pub collectible: bool, #[serde(default)] pub rotation: Vec3,
    #[serde(skip, default = "yes")] pub active: bool,
}
fn yes() -> bool { true }

#[derive(Clone, Serialize, Deserialize)]
pub struct Light { pub position: Vec3, pub intensity: f32 }

pub struct Hit { pub index: usize, pub point: Vec3, pub normal: Vec3, pub material: Material }

#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Scene {
    pub objects: Vec<Object>,
    pub lights: Vec<Light>,
    #[serde(default)] pub bodies: Vec<crate::physics::Body>,
    #[serde(default)] pub env: crate::lighting::Environment,
    #[serde(default)] pub style: crate::style::Style, #[serde(default)] pub scripts: Vec<crate::scripting::Script>,
}

fn axis(v: Vec3, i: usize) -> f32 { match i { 0 => v.x, 1 => v.y, _ => v.z } }
fn unit(i: usize, s: f32) -> Vec3 {
    match i { 0 => Vec3::new(s, 0.0, 0.0), 1 => Vec3::new(0.0, s, 0.0), _ => Vec3::new(0.0, 0.0, s) }
}

impl Object {
    fn make(name: &str, shape: Shape, material: Material) -> Self {
        Self { name: name.into(), shape, material, behavior: Behavior::None, collectible: false, active: true, rotation: Vec3::default() }
    }
    pub fn sphere(name: &str, center: Vec3, radius: f32, color: Vec3, reflectivity: f32) -> Self {
        let mut m = Material::color(color);
        m.reflectivity = reflectivity;
        Self::make(name, Shape::Sphere { center, radius }, m)
    }
    pub fn plane(name: &str, point: Vec3, normal: Vec3) -> Self {
        let mut m = Material::color(Vec3::new(0.9, 0.9, 0.9));
        m.reflectivity = 0.2;
        m.checker = true;
        Self::make(name, Shape::Plane { point, normal }, m)
    }
    pub fn cuboid(name: &str, center: Vec3, size: Vec3, color: Vec3) -> Self {
        Self::make(name, Shape::Cuboid { center, size }, Material::color(color))
    }
    pub fn with(mut self, m: Material) -> Self { self.material = m; self }
}

impl Shape {
    pub fn position(&self) -> Vec3 {
        match *self {
            Shape::Sphere { center, .. } | Shape::Cuboid { center, .. } => center,
            Shape::Plane { point, .. } => point,
        }
    }

    pub fn set_position(&mut self, p: Vec3) {
        match self {
            Shape::Sphere { center, .. } | Shape::Cuboid { center, .. } => *center = p,
            Shape::Plane { point, .. } => *point = p,
        }
    }

    /// Bounding box; None for infinite planes
    pub fn bounds(&self) -> Option<(Vec3, Vec3)> {
        match *self {
            Shape::Sphere { center, radius } => {
                let r = Vec3::new(radius, radius, radius);
                Some((center - r, center + r))
            }
            Shape::Cuboid { center, size } => Some((center - size * 0.5, center + size * 0.5)),
            Shape::Plane { .. } => None,
        }
    }

    pub fn intersect(&self, ray: &Ray, t_min: f32, t_max: f32) -> Option<(f32, Vec3)> {
        match *self {
            Shape::Sphere { center, radius } => {
                let oc = ray.origin - center;
                let b = oc.dot(ray.dir);
                let disc = b * b - (oc.dot(oc) - radius * radius);
                if disc < 0.0 { return None; }
                let sq = disc.sqrt();
                let mut t = -b - sq;
                if t < t_min { t = -b + sq; }
                if t < t_min || t > t_max { return None; }
                Some((t, (ray.at(t) - center) * (1.0 / radius)))
            }
            Shape::Plane { point, normal } => {
                let denom = normal.dot(ray.dir);
                if denom.abs() < 1e-6 { return None; }
                let t = (point - ray.origin).dot(normal) / denom;
                if t < t_min || t > t_max { return None; }
                Some((t, normal))
            }
            Shape::Cuboid { center, size } => {
                let lo = center - size * 0.5;
                let hi = center + size * 0.5;
                let (mut tn, mut tf) = (f32::MIN, f32::MAX);
                let (mut n_near, mut n_far) = (Vec3::default(), Vec3::default());
                for i in 0..3 {
                    let (o, d) = (axis(ray.origin, i), axis(ray.dir, i));
                    let (l, h) = (axis(lo, i), axis(hi, i));
                    if d.abs() < 1e-9 {
                        if o < l || o > h { return None; }
                        continue;
                    }
                    let inv = 1.0 / d;
                    let (mut t0, mut t1) = ((l - o) * inv, (h - o) * inv);
                    let mut sign = -1.0;
                    if t0 > t1 { std::mem::swap(&mut t0, &mut t1); sign = 1.0; }
                    if t0 > tn { tn = t0; n_near = unit(i, sign); }
                    if t1 < tf { tf = t1; n_far = unit(i, -sign); }
                    if tn > tf { return None; }
                }
                let (t, n) = if tn >= t_min { (tn, n_near) } else { (tf, n_far) };
                if t < t_min || t > t_max { None } else { Some((t, n)) }
            }
        }
    }
}

impl Scene {
    pub fn intersect(&self, ray: &Ray, t_min: f32, t_max: f32) -> Option<Hit> {
        let mut closest = None;
        let mut best = t_max;
        for (index, obj) in self.objects.iter().enumerate().filter(|(_, o)| o.active) {
            if let Some((t, normal)) = obj.intersect(ray, t_min, best) {
                best = t;
                closest = Some(Hit { index, point: ray.at(t), normal, material: obj.material });
            }
        }
        closest
    }

    pub fn pick(&self, ray: &Ray) -> Option<usize> {
        self.intersect(ray, 1e-3, f32::MAX).map(|h| h.index)
    }

    pub fn demo() -> Self {
        let mut s = Scene::default();
        s.objects.push(Object::plane("Floor", Vec3::new(0.0, 0.0, 0.0), Vec3::new(0.0, 1.0, 0.0)));

        let mut red = Object::sphere("Red Ball", Vec3::new(0.0, 1.0, -5.0), 1.0, Vec3::new(0.9, 0.2, 0.2), 0.1);
        red.behavior = Behavior::Bob { height: 1.5, speed: 2.0 };
        s.objects.push(red);
        s.objects.push(Object::sphere("Mirror", Vec3::new(2.5, 1.0, -6.0), 1.0, Vec3::new(0.9, 0.9, 0.9), 0.8));

        let mut green = Object::sphere("Green Ball", Vec3::new(-2.5, 0.7, -4.0), 0.7, Vec3::new(0.2, 0.8, 0.3), 0.0);
        green.behavior = Behavior::Orbit { radius: 1.5, speed: 1.0 };
        s.objects.push(green);

        s.objects.push(Object::cuboid("Crate", Vec3::new(-1.5, 0.5, -8.0), Vec3::new(1.0, 1.0, 1.0),
                                      Vec3::new(0.6, 0.4, 0.2)));

        for (i, x) in [-4.0f32, 0.0, 4.0].iter().enumerate() {
            let mut orb = Object::sphere(&format!("Orb {}", i + 1), Vec3::new(*x, 1.0, -10.0), 0.35,
                                         Vec3::new(1.0, 0.85, 0.1), 0.3);
            orb.collectible = true;
            orb.behavior = Behavior::Bob { height: 0.4, speed: 3.0 };
            orb.material.emissive = 0.6;
            s.objects.push(orb);
        }
        s.lights.push(Light { position: Vec3::new(5.0, 8.0, 0.0), intensity: 0.9 });
        s
    }
}

// ---------- rotation ----------
pub type M3 = [[f32; 3]; 3];

fn mm(a: M3, b: M3) -> M3 {
    let mut r = [[0.0f32; 3]; 3];
    for i in 0..3 { for j in 0..3 { r[i][j] = (0..3).map(|k| a[i][k] * b[k][j]).sum(); } }
    r
}
pub fn mv(m: &M3, v: Vec3) -> Vec3 {
    Vec3::new(m[0][0] * v.x + m[0][1] * v.y + m[0][2] * v.z,
              m[1][0] * v.x + m[1][1] * v.y + m[1][2] * v.z,
              m[2][0] * v.x + m[2][1] * v.y + m[2][2] * v.z)
}
fn mtv(m: &M3, v: Vec3) -> Vec3 {
    Vec3::new(m[0][0] * v.x + m[1][0] * v.y + m[2][0] * v.z,
              m[0][1] * v.x + m[1][1] * v.y + m[2][1] * v.z,
              m[0][2] * v.x + m[1][2] * v.y + m[2][2] * v.z)
}

/// Rotation in degrees, applied as Y (yaw) * X (pitch) * Z (roll), like Unity
pub fn rotation_matrix(r: Vec3) -> M3 {
    let (x, y, z) = (r.x.to_radians(), r.y.to_radians(), r.z.to_radians());
    let (sx, cx, sy, cy, sz, cz) = (x.sin(), x.cos(), y.sin(), y.cos(), z.sin(), z.cos());
    let rx = [[1.0, 0.0, 0.0], [0.0, cx, -sx], [0.0, sx, cx]];
    let ry = [[cy, 0.0, sy], [0.0, 1.0, 0.0], [-sy, 0.0, cy]];
    let rz = [[cz, -sz, 0.0], [sz, cz, 0.0], [0.0, 0.0, 1.0]];
    mm(mm(ry, rx), rz)
}

impl Object {
    pub fn rotated(&self) -> bool { self.rotation != Vec3::default() }

    /// Ray hit that respects the object's rotation
    pub fn intersect(&self, ray: &Ray, t_min: f32, t_max: f32) -> Option<(f32, Vec3)> {
        if !self.rotated() { return self.shape.intersect(ray, t_min, t_max); }
        let m = rotation_matrix(self.rotation);
        let c = self.shape.position();
        let local = Ray { origin: mtv(&m, ray.origin - c) + c, dir: mtv(&m, ray.dir) };
        self.shape.intersect(&local, t_min, t_max).map(|(t, n)| (t, mv(&m, n)))
    }

    /// Bounding box of the rotated object (None for infinite planes)
    pub fn bounds(&self) -> Option<(Vec3, Vec3)> {
        let (lo, hi) = self.shape.bounds()?;
        if !self.rotated() { return Some((lo, hi)); }
        let m = rotation_matrix(self.rotation);
        let c = self.shape.position();
        let (mut a, mut b) = (Vec3::new(f32::MAX, f32::MAX, f32::MAX), Vec3::new(f32::MIN, f32::MIN, f32::MIN));
        for i in 0..8 {
            let k = Vec3::new(if i & 1 == 0 { lo.x } else { hi.x }, if i & 2 == 0 { lo.y } else { hi.y }, if i & 4 == 0 { lo.z } else { hi.z });
            let p = mv(&m, k - c) + c;
            a = Vec3::new(a.x.min(p.x), a.y.min(p.y), a.z.min(p.z));
            b = Vec3::new(b.x.max(p.x), b.y.max(p.y), b.z.max(p.z));
        }
        Some((a, b))
    }
}
