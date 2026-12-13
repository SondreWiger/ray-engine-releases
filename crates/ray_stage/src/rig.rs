//! The physical rig: where each real screen sits around the viewer, measured
//! in metres in the set's own space (the ship's cockpit, say).
//!
//! Set space is right-handed, Y up, and -Z is "forward" on the set, the same
//! convention as Ray Engine cameras. A ship in the engine carries the set
//! with it: the engine gives us the ship's world transform each frame and
//! every screen's camera follows it.

use glam::{DVec3, Mat4, Quat, Vec3};
use serde::{Deserialize, Serialize};

/// One screen's place on the set.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ScreenPlacement {
    /// Centre of the visible picture area, in metres.
    pub center: Vec3,
    /// Direction you look through the screen, from the viewer side.
    pub facing: Vec3,
    /// Up direction of the picture.
    pub up: Vec3,
    /// Visible picture area in metres (not the bezel).
    pub size: [f32; 2],
}

impl ScreenPlacement {
    /// A screen `distance` metres from the origin, turned `yaw_deg` to the
    /// left of forward (so 90 is port, -90 starboard, 180 aft), and tilted
    /// `pitch_deg` upward.
    pub fn around(distance: f32, yaw_deg: f32, pitch_deg: f32, size: [f32; 2]) -> Self {
        let rot = Quat::from_rotation_y(yaw_deg.to_radians())
            * Quat::from_rotation_x(pitch_deg.to_radians());
        let facing = rot * Vec3::NEG_Z;
        Self {
            center: facing * distance,
            facing,
            up: rot * Vec3::Y,
            size,
        }
    }

    /// Unit vectors right, up and normal (normal points back at the viewer).
    pub fn basis(&self) -> (Vec3, Vec3, Vec3) {
        let f = self.facing.normalize();
        let r = f.cross(self.up).normalize();
        let u = r.cross(f);
        (r, u, -f)
    }

    /// Lower-left, lower-right and upper-left corners.
    pub fn corners(&self) -> (Vec3, Vec3, Vec3) {
        let (r, u, _) = self.basis();
        let hw = r * self.size[0] * 0.5;
        let hh = u * self.size[1] * 0.5;
        (
            self.center - hw - hh,
            self.center + hw - hh,
            self.center - hw + hh,
        )
    }
}

/// Where the set (the ship) is in the world this frame. Position is f64:
/// at orbital distances f32 is only good to about a metre, so everything
/// is rendered relative to the eye ("camera-relative rendering").
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct SetPose {
    pub position: DVec3,
    pub rotation: Quat,
}

impl SetPose {
    pub const IDENTITY: Self = Self { position: DVec3::ZERO, rotation: Quat::IDENTITY };

    pub fn to_world(&self, p: Vec3) -> DVec3 {
        self.position + (self.rotation * p).as_dvec3()
    }
}

/// View and projection for one screen. Matrices are for wgpu: right-handed
/// view space, clip depth 0..1.
///
/// `view` takes a world position *relative to `eye`* (that is,
/// `(p_world - eye).as_vec3()`), never an absolute one.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScreenView {
    pub view: Mat4,
    pub proj: Mat4,
    /// The eye in world space.
    pub eye: DVec3,
}

impl ScreenView {
    pub fn view_proj(&self) -> Mat4 {
        self.proj * self.view
    }

    /// Normalised device coordinates of a world point.
    pub fn project(&self, p_world: DVec3) -> Vec3 {
        self.view_proj().project_point3((p_world - self.eye).as_vec3())
    }

    /// World direction through a point on the screen, in NDC (-1..1).
    pub fn ray(&self, ndc_x: f32, ndc_y: f32) -> Vec3 {
        let inv = self.view_proj().inverse();
        inv.project_point3(Vec3::new(ndc_x, ndc_y, 0.5)).normalize()
    }
}

/// An off-centre perspective frustum (like glFrustum), depth 0..1.
pub fn frustum_rh_zo(l: f32, r: f32, b: f32, t: f32, n: f32, f: f32) -> Mat4 {
    Mat4::from_cols_array(&[
        2.0 * n / (r - l), 0.0, 0.0, 0.0,
        0.0, 2.0 * n / (t - b), 0.0, 0.0,
        (r + l) / (r - l), (t + b) / (t - b), f / (n - f), -1.0,
        0.0, 0.0, n * f / (n - f), 0.0,
    ])
}

/// The screen as a window: what a viewer at `eye` would see through a hole
/// in the wall the exact size and place of the screen.
///
/// This is the generalised perspective projection (Kooima, 2008). The
/// frustum is off-centre whenever the eye is not straight in front of the
/// screen's middle, which is what makes neighbouring screens line up with
/// each other at the corners instead of each being its own camera.
///
/// `set` places the set in the world (for a ship: its pose).
pub fn window_view(
    screen: &ScreenPlacement,
    eye: Vec3,
    set: SetPose,
    near: f32,
    far: f32,
) -> ScreenView {
    let (pa, pb, pc) = screen.corners();
    let (vr, vu, vn) = screen.basis();
    let va = pa - eye;
    let vb = pb - eye;
    let vc = pc - eye;
    // Distance from the eye to the screen plane. Behind the screen, there
    // is no sensible window: clamp so the maths stays finite.
    let d = (-va.dot(vn)).max(1e-4);
    let k = near / d;
    let l = vr.dot(va) * k;
    let r = vr.dot(vb) * k;
    let b = vu.dot(va) * k;
    let t = vu.dot(vc) * k;
    let proj = frustum_rh_zo(l, r, b, t, near, far);

    ScreenView {
        view: eye_relative_view(vr, vu, vn, set),
        proj,
        eye: set.to_world(eye),
    }
}

/// A plain camera that ignores where the viewer stands: a fixed lens
/// pointing the way the screen faces. Use it when nobody's head position
/// matters (background plates, a screen seen from across the room).
pub fn fixed_view(
    screen: &ScreenPlacement,
    vertical_fov_deg: f32,
    set: SetPose,
    near: f32,
    far: f32,
) -> ScreenView {
    let (r, u, n) = screen.basis();
    let view = eye_relative_view(r, u, n, set);
    let aspect = screen.size[0] / screen.size[1];
    let t = near * (vertical_fov_deg.to_radians() * 0.5).tan();
    ScreenView {
        view,
        proj: frustum_rh_zo(-t * aspect, t * aspect, -t, t, near, far),
        eye: set.to_world(screen.center),
    }
}

/// Eye-relative world offset -> view space with axes (right, up, normal).
fn eye_relative_view(r: Vec3, u: Vec3, n: Vec3, set: SetPose) -> Mat4 {
    let set_basis = Mat4::from_cols(r.extend(0.0), u.extend(0.0), n.extend(0.0), glam::Vec4::W);
    set_basis.transpose() * Mat4::from_quat(set.rotation.inverse())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn to_ndc(v: &ScreenView, p: Vec3) -> Vec3 {
        v.project(p.as_dvec3())
    }

    #[test]
    fn screen_corners_land_on_ndc_corners() {
        let s = ScreenPlacement::around(1.0, 30.0, 10.0, [0.6, 0.34]);
        // Eye off to one side and below: an off-centre frustum.
        let eye = Vec3::new(0.2, -0.1, 0.05);
        let v = window_view(&s, eye, SetPose::IDENTITY, 0.1, 1000.0);
        let (pa, pb, pc) = s.corners();
        assert!(to_ndc(&v, pa).truncate().abs_diff_eq(glam::vec2(-1.0, -1.0), 1e-4));
        assert!(to_ndc(&v, pb).truncate().abs_diff_eq(glam::vec2(1.0, -1.0), 1e-4));
        assert!(to_ndc(&v, pc).truncate().abs_diff_eq(glam::vec2(-1.0, 1.0), 1e-4));
    }

    #[test]
    fn a_point_beyond_the_window_is_seen_along_the_sightline() {
        // Anything on the ray eye -> screen point must land on that point
        // of the screen, however far away it is.
        let s = ScreenPlacement::around(0.8, -60.0, 0.0, [0.5, 0.3]);
        let eye = Vec3::new(-0.1, 0.05, 0.0);
        let v = window_view(&s, eye, SetPose::IDENTITY, 0.05, 1e6);
        let (r, u, _) = s.basis();
        let on_screen = s.center + r * 0.1 + u * 0.05;
        let far_away = eye + (on_screen - eye) * 5000.0;
        let a = to_ndc(&v, on_screen).truncate();
        let b = to_ndc(&v, far_away).truncate();
        assert!(a.abs_diff_eq(b, 1e-3), "{a} vs {b}");
    }

    #[test]
    fn the_set_moves_with_the_ship() {
        let s = ScreenPlacement::around(1.0, 0.0, 0.0, [0.6, 0.34]);
        let eye = Vec3::ZERO;
        // 7,000 km from Earth's centre: low orbit.
        let ship = SetPose {
            position: DVec3::new(7.0e6, 0.0, 0.0),
            rotation: Quat::from_rotation_z(0.7),
        };
        let at_rest = window_view(&s, eye, SetPose::IDENTITY, 0.1, 100.0);
        let moving = window_view(&s, eye, ship, 0.1, 100.0);
        let p_set = Vec3::new(0.1, 0.2, -5.0);
        let a = to_ndc(&at_rest, p_set);
        let b = moving.project(ship.to_world(p_set));
        assert!(a.abs_diff_eq(b, 1e-5), "{a} vs {b}");
    }

    #[test]
    fn depth_is_zero_to_one() {
        let s = ScreenPlacement::around(1.0, 0.0, 0.0, [0.6, 0.34]);
        let v = window_view(&s, Vec3::ZERO, SetPose::IDENTITY, 0.5, 100.0);
        let near = to_ndc(&v, Vec3::new(0.0, 0.0, -0.5)).z;
        let far = to_ndc(&v, Vec3::new(0.0, 0.0, -100.0)).z;
        assert!((near - 0.0).abs() < 1e-5 && (far - 1.0).abs() < 1e-4);
    }
}
