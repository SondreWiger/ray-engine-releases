use crate::math::{Ray, Vec3};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, PartialEq, Default, Debug, Serialize, Deserialize)]
pub enum Projection { #[default] Perspective, Isometric, TopDown }

impl Projection {
    pub const ALL: [Projection; 3] = [Projection::Perspective, Projection::Isometric, Projection::TopDown];
    pub fn name(self) -> &'static str {
        match self {
            Projection::Perspective => "Perspective 3D",
            Projection::Isometric => "Isometric",
            Projection::TopDown => "Top-down",
        }
    }
}

#[derive(Clone)]
pub struct Camera {
    pub position: Vec3,
    pub yaw: f32,
    pub pitch: f32,
    pub fov: f32,
    pub projection: Projection,
    pub ortho_size: f32, // half the view height in world units (isometric / top-down zoom)
}

impl Camera {
    pub fn new(position: Vec3) -> Self {
        Self { position, yaw: 0.0, pitch: 0.0, fov: 70f32.to_radians(),
               projection: Projection::Perspective, ortho_size: 8.0 }
    }

    pub fn is_ortho(&self) -> bool { self.projection != Projection::Perspective }

    /// Isometric and top-down lock the pitch; yaw still rotates the view
    pub fn effective_pitch(&self) -> f32 {
        match self.projection {
            Projection::Perspective => self.pitch,
            Projection::Isometric => -(35.264f32).to_radians(),
            Projection::TopDown => -(89.0f32).to_radians(),
        }
    }

    pub fn forward(&self) -> Vec3 {
        let p = self.effective_pitch();
        Vec3::new(self.yaw.sin() * p.cos(), p.sin(), -self.yaw.cos() * p.cos())
    }
    pub fn flat_forward(&self) -> Vec3 { Vec3::new(self.yaw.sin(), 0.0, -self.yaw.cos()) }
    pub fn flat_right(&self) -> Vec3 { Vec3::new(self.yaw.cos(), 0.0, self.yaw.sin()) }

    pub fn basis(&self) -> (Vec3, Vec3, Vec3) {
        let f = self.forward();
        let r = f.cross(Vec3::new(0.0, 1.0, 0.0)).normalize();
        (f, r, r.cross(f))
    }

    pub fn ray_for_pixel(&self, x: usize, y: usize, w: usize, h: usize) -> Ray {
        let (f, r, u) = self.basis();
        let aspect = w as f32 / h as f32;
        let nx = 2.0 * (x as f32 + 0.5) / w as f32 - 1.0;
        let ny = 1.0 - 2.0 * (y as f32 + 0.5) / h as f32;
        if self.is_ortho() {
            Ray { origin: self.position + r * (nx * aspect * self.ortho_size) + u * (ny * self.ortho_size), dir: f }
        } else {
            let s = (self.fov * 0.5).tan();
            Ray { origin: self.position, dir: (f + r * (nx * aspect * s) + u * (ny * s)).normalize() }
        }
    }

    /// World position -> pixel position (for floating UI text, markers, etc.)
    pub fn project(&self, p: Vec3, w: f32, h: f32) -> Option<(f32, f32)> {
        let (f, r, u) = self.basis();
        let d = p - self.position;
        let aspect = w / h;
        let (nx, ny) = if self.is_ortho() {
            (d.dot(r) / (aspect * self.ortho_size), d.dot(u) / self.ortho_size)
        } else {
            let z = d.dot(f);
            if z < 0.05 { return None; }
            let s = (self.fov * 0.5).tan();
            (d.dot(r) / (z * aspect * s), d.dot(u) / (z * s))
        };
        Some(((nx + 1.0) * 0.5 * w, (1.0 - ny) * 0.5 * h))
    }

    /// Place the camera `distance` back from `target` along its view direction
    pub fn look_at(&mut self, target: Vec3, distance: f32) {
        self.position = target - self.forward() * distance;
    }
}
