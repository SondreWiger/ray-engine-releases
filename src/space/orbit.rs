//! Orbital mechanics for Ray Engine.
//!
//! Everything here runs in f64 and SI units (metres, seconds, kilograms), because
//! orbits span millions of metres and f32 runs out of precision long before that.
//! Rendering converts to camera-relative f32 at the very end.
//!
//! The model:
//! - A [`System`] holds [`Body`]s. A body with `mu > 0` attracts everything else
//!   (planets, moons). A body with `mu == 0` is a test particle (ships): it feels
//!   gravity but does not pull back, so thousands of ships cost nothing extra.
//! - Every body can name a `parent`, the body it orbits. The parent only matters for
//!   reporting (orbital elements, altitude, predicted paths) and for the orbit frame
//!   used by thrust; gravity is always summed over all massive bodies.
//! - Ships carry an engine: thrust in newtons, specific impulse, dry mass. Burning
//!   uses up propellant by the rocket equation and stops when the tank is empty.
//! - [`System::step`] advances time with a kick-drift-kick leapfrog integrator split
//!   into sub-steps no longer than `max_step`. Leapfrog keeps orbital energy bounded
//!   for as long as you run it, which is what you want for real-time orbits and
//!   time warp.
use std::ops::{Add, AddAssign, Div, Mul, Neg, Sub, SubAssign};

/// Standard gravity, used to turn specific impulse (s) into exhaust velocity (m/s)
pub const G0: f64 = 9.806_65;

/// Earth: gravitational parameter (m^3/s^2), mean radius (m), sidereal day (s)
pub const EARTH_MU: f64 = 3.986_004_418e14;
pub const EARTH_RADIUS: f64 = 6_371_000.0;
pub const EARTH_DAY: f64 = 86_164.0905;
/// Moon: gravitational parameter, radius, mean distance from Earth
pub const MOON_MU: f64 = 4.904_869_5e12;
pub const MOON_RADIUS: f64 = 1_737_400.0;
pub const MOON_DISTANCE: f64 = 384_400_000.0;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct DVec3 { pub x: f64, pub y: f64, pub z: f64 }

impl DVec3 {
    pub const ZERO: DVec3 = DVec3 { x: 0.0, y: 0.0, z: 0.0 };
    pub const X: DVec3 = DVec3 { x: 1.0, y: 0.0, z: 0.0 };
    pub const Y: DVec3 = DVec3 { x: 0.0, y: 1.0, z: 0.0 };
    pub const Z: DVec3 = DVec3 { x: 0.0, y: 0.0, z: 1.0 };
    pub const fn new(x: f64, y: f64, z: f64) -> Self { Self { x, y, z } }
    pub fn dot(self, o: DVec3) -> f64 { self.x * o.x + self.y * o.y + self.z * o.z }
    pub fn cross(self, o: DVec3) -> DVec3 {
        DVec3::new(self.y * o.z - self.z * o.y, self.z * o.x - self.x * o.z, self.x * o.y - self.y * o.x)
    }
    pub fn length(self) -> f64 { self.dot(self).sqrt() }
    pub fn length_sq(self) -> f64 { self.dot(self) }
    pub fn normalize(self) -> DVec3 {
        let l = self.length();
        if l > 0.0 { self / l } else { DVec3::ZERO }
    }
    /// Rotate around a unit axis by `angle` radians (Rodrigues)
    pub fn rotate(self, axis: DVec3, angle: f64) -> DVec3 {
        let (s, c) = angle.sin_cos();
        self * c + axis.cross(self) * s + axis * (axis.dot(self) * (1.0 - c))
    }
}

impl Add for DVec3 { type Output = DVec3; fn add(self, o: DVec3) -> DVec3 { DVec3::new(self.x + o.x, self.y + o.y, self.z + o.z) } }
impl Sub for DVec3 { type Output = DVec3; fn sub(self, o: DVec3) -> DVec3 { DVec3::new(self.x - o.x, self.y - o.y, self.z - o.z) } }
impl Mul<f64> for DVec3 { type Output = DVec3; fn mul(self, s: f64) -> DVec3 { DVec3::new(self.x * s, self.y * s, self.z * s) } }
impl Div<f64> for DVec3 { type Output = DVec3; fn div(self, s: f64) -> DVec3 { DVec3::new(self.x / s, self.y / s, self.z / s) } }
impl Neg for DVec3 { type Output = DVec3; fn neg(self) -> DVec3 { DVec3::new(-self.x, -self.y, -self.z) } }
impl AddAssign for DVec3 { fn add_assign(&mut self, o: DVec3) { *self = *self + o; } }
impl SubAssign for DVec3 { fn sub_assign(&mut self, o: DVec3) { *self = *self - o; } }

/// A rocket engine. `throttle` (0..1) and `direction` (world frame, unit) are set by
/// whoever flies the ship; the integrator burns propellant while throttle > 0.
#[derive(Clone, Debug)]
pub struct Engine {
    pub max_thrust: f64,
    pub isp: f64,
    pub throttle: f64,
    pub direction: DVec3,
    /// Never runs out of propellant (mass stays the same). On by default in the demo.
    pub unlimited: bool,
}

impl Engine {
    pub fn new(max_thrust: f64, isp: f64) -> Self { Self { max_thrust, isp, throttle: 0.0, direction: DVec3::ZERO, unlimited: false } }
    /// Propellant used per second at full throttle (kg/s)
    pub fn mass_flow(&self) -> f64 { self.max_thrust / (self.isp * G0) }
}

#[derive(Clone, Debug)]
pub struct Body {
    pub name: String,
    /// G * mass (m^3/s^2). Zero for ships: they feel gravity but exert none.
    pub mu: f64,
    pub radius: f64,
    pub pos: DVec3,
    pub vel: DVec3,
    /// The body this one orbits, for elements, altitude and the orbit frame
    pub parent: Option<usize>,
    /// Pinned in place (the root of a scene, e.g. Earth when you don't simulate the Sun)
    pub fixed: bool,
    /// Current mass (kg); only matters for bodies with an engine
    pub mass: f64,
    pub dry_mass: f64,
    pub engine: Option<Engine>,
    /// Set when the body hits the surface of a massive body; it then rides along with it
    pub landed_on: Option<usize>,
    /// A drawn route the body flies on autopilot (needs an engine)
    pub route: Option<Route>,
}

impl Body {
    pub fn planet(name: &str, mu: f64, radius: f64) -> Self {
        Self { name: name.into(), mu, radius, pos: DVec3::ZERO, vel: DVec3::ZERO, parent: None, fixed: false,
               mass: mu / 6.674_30e-11, dry_mass: 0.0, engine: None, landed_on: None, route: None }
    }
    pub fn ship(name: &str, wet_mass: f64, dry_mass: f64, engine: Engine) -> Self {
        Self { name: name.into(), mu: 0.0, radius: 5.0, pos: DVec3::ZERO, vel: DVec3::ZERO, parent: None, fixed: false,
               mass: wet_mass, dry_mass, engine: Some(engine), landed_on: None, route: None }
    }
    pub fn fuel(&self) -> f64 { (self.mass - self.dry_mass).max(0.0) }
    /// Velocity change left in the tank (rocket equation)
    pub fn delta_v_left(&self) -> f64 {
        match &self.engine {
            Some(e) if e.unlimited => f64::INFINITY,
            Some(e) if self.dry_mass > 0.0 => e.isp * G0 * (self.mass / self.dry_mass).ln(),
            _ => 0.0,
        }
    }
}

/// Classical description of an orbit around a parent body
#[derive(Clone, Copy, Debug)]
pub struct Elements {
    /// Semi-major axis (m); negative for escape trajectories
    pub a: f64,
    pub e: f64,
    /// Inclination (rad) against the parent's equator (the XZ plane, +Y is north)
    pub inclination: f64,
    /// Closest / farthest distance from the parent's centre (m); apoapsis is infinite when e >= 1
    pub periapsis: f64,
    pub apoapsis: f64,
    /// Orbital period (s); infinite for escape trajectories
    pub period: f64,
    /// Angle along the orbit from periapsis (rad, 0..2pi). For circular orbits, measured from the ascending node.
    pub true_anomaly: f64,
    /// Longitude of the ascending node (rad): where the orbit crosses the equator going north, from +X
    pub lan: f64,
    /// Argument of periapsis (rad): from the ascending node to periapsis, along the motion
    pub arg_periapsis: f64,
    /// Specific orbital energy (J/kg)
    pub energy: f64,
}

impl Elements {
    pub fn from_state(r: DVec3, v: DVec3, mu: f64) -> Self {
        let rl = r.length();
        let h = r.cross(v);
        let energy = v.length_sq() * 0.5 - mu / rl;
        let ev = v.cross(h) / mu - r / rl;
        let e = ev.length();
        let a = -mu / (2.0 * energy);
        let hl = h.length().max(1e-12);
        let inclination = (h.y / hl).clamp(-1.0, 1.0).acos();
        let periapsis = if e < 1.0 { a * (1.0 - e) } else { h.length_sq() / mu / (1.0 + e) };
        let apoapsis = if e < 1.0 { a * (1.0 + e) } else { f64::INFINITY };
        let period = if e < 1.0 { std::f64::consts::TAU * (a * a * a / mu).sqrt() } else { f64::INFINITY };
        let hn = h / hl;
        // Ascending node: where the orbit crosses the equator heading north (+Y)
        let node = DVec3::Y.cross(hn);
        let node = if node.length() > 1e-9 { node.normalize() } else { DVec3::X };
        let lan = wrap(f64::atan2(-node.z, node.x));
        let side = hn.cross(node);
        let peri_dir = if e > 1e-9 { ev / e } else { node };
        let arg_periapsis = if e > 1e-9 { wrap(f64::atan2(peri_dir.dot(side), peri_dir.dot(node))) } else { 0.0 };
        let q = hn.cross(peri_dir);
        let true_anomaly = wrap(f64::atan2(r.dot(q), r.dot(peri_dir)));
        Self { a, e, inclination, periapsis, apoapsis, period, true_anomaly, lan, arg_periapsis, energy }
    }
}

fn wrap(a: f64) -> f64 { a.rem_euclid(std::f64::consts::TAU) }

/// Position and velocity (relative to the parent) for an orbit given by its shape and orientation.
/// Altitudes are measured from the centre here: pass radius + altitude.
pub fn state_from_orbit(mu: f64, periapsis: f64, apoapsis: f64, inclination: f64, lan: f64, arg_periapsis: f64,
                        true_anomaly: f64) -> (DVec3, DVec3) {
    let (rp, ra) = (periapsis.min(apoapsis), periapsis.max(apoapsis));
    let a = (rp + ra) / 2.0;
    let e = (ra - rp) / (ra + rp);
    let node = DVec3::X.rotate(DVec3::Y, lan);
    let h = DVec3::Y.rotate(node, inclination);
    let p = node.rotate(h, arg_periapsis);
    let q = h.cross(p);
    let semi_latus = a * (1.0 - e * e);
    let (s, c) = true_anomaly.sin_cos();
    let r = semi_latus / (1.0 + e * c);
    let pos = (p * c + q * s) * r;
    let vel = (p * -s + q * (e + c)) * (mu / semi_latus).sqrt();
    (pos, vel)
}

/// A path drawn on the map that a ship flies on autopilot. Points are relative to the
/// ship's parent body, so the route moves with the planet.
#[derive(Clone, Debug)]
pub struct Route {
    pub points: Vec<DVec3>,
    /// Speed along the route (m/s); 0 = orbital speed for the current height
    pub speed: f64,
    pub looped: bool,
    /// Index of the point being flown towards
    pub next: usize,
    /// Most acceleration the autopilot may use (m/s^2), on top of cancelling gravity
    pub max_accel: f64,
    pub active: bool,
}

impl Route {
    pub fn new(points: Vec<DVec3>) -> Self {
        Self { points, speed: 0.0, looped: true, next: 1, max_accel: 30.0, active: true }
    }

    fn segment(&self) -> Option<(DVec3, DVec3)> {
        let n = self.points.len();
        if n < 2 || self.next >= n { return None; }
        let prev = if self.next == 0 { self.points[n - 1] } else { self.points[self.next - 1] };
        Some((prev, self.points[self.next]))
    }

    fn speed_at(&self, r: DVec3, mu: f64) -> f64 {
        if self.speed > 0.0 { self.speed } else { (mu / r.length().max(1.0)).sqrt() }
    }

    /// Acceleration (on top of gravity) that steers a ship at r, v towards and along the route.
    /// `gravity` is the gravitational acceleration there, which the autopilot cancels.
    pub fn command(&self, r: DVec3, v: DVec3, gravity: DVec3, mu: f64) -> DVec3 {
        let Some((a, b)) = self.segment() else { return DVec3::ZERO };
        if !self.active { return DVec3::ZERO; }
        let seg = b - a;
        let len = seg.length().max(1.0);
        let t = ((r - a).dot(seg) / (len * len)).clamp(0.0, 1.0);
        let closest = a + seg * t;
        let speed = self.speed_at(r, mu).min(self.corner_limit(r));
        let along = seg / len;
        // Head along the segment, and pull back onto it with a 30 s time constant
        let mut correction = (closest - r) / 30.0;
        if correction.length() > speed { correction = correction.normalize() * speed; }
        let want = along * speed + correction;
        let mut acc = (want - v) / 5.0 - gravity;
        let l = acc.length();
        if l > self.max_accel { acc = acc * (self.max_accel / l); }
        acc
    }

    /// Fastest speed that still lets the ship brake for the next sharp turn ahead
    fn corner_limit(&self, r: DVec3) -> f64 {
        let n = self.points.len();
        let Some((_, mut b)) = self.segment() else { return f64::INFINITY };
        let mut dir = (b - r).normalize();
        let mut dist = (b - r).length();
        let base = self.speed.max(1.0);
        let brake = self.max_accel * 0.5;
        let mut limit = f64::INFINITY;
        let mut k = self.next;
        for _ in 0..n.min(64) {
            let k2 = if k + 1 < n { k + 1 } else if self.looped { 0 } else { break };
            let c = self.points[k2];
            let ndir = (c - b).normalize();
            let cos = dir.dot(ndir).clamp(-1.0, 1.0);
            if cos < 0.94 {
                // Corner speed: tight turns are taken slowly, with turn radius v^2 / a kept small
                let v_corner = (self.max_accel * 0.5 * (b - c).length().min(50_000.0) * (1.0 + cos)).sqrt();
                limit = limit.min((v_corner * v_corner + 2.0 * brake * dist).sqrt());
            }
            dist += (c - b).length();
            if dist > base * base / brake * 2.0 { break; }
            dir = ndir;
            b = c;
            k = k2;
        }
        limit
    }

    /// Move on to the next point once the ship is past the current one
    pub fn advance(&mut self, r: DVec3) {
        let n = self.points.len();
        if n < 2 { return; }
        for _ in 0..n {
            let Some((a, b)) = self.segment() else { break };
            let seg = b - a;
            let past = (r - a).dot(seg) >= seg.length_sq();
            if !past { break; }
            self.next += 1;
            if self.next >= n {
                if self.looped { self.next = 0; } else { self.active = false; self.next = n - 1; break; }
            }
        }
    }
}

/// Local orbit frame around the parent: the directions pilots burn in
#[derive(Clone, Copy, Debug)]
pub struct OrbitFrame {
    pub prograde: DVec3,
    /// Out from the parent's centre, made perpendicular to prograde
    pub radial_out: DVec3,
    /// Along the orbit's angular momentum (perpendicular to the orbital plane)
    pub normal: DVec3,
}

impl OrbitFrame {
    pub fn from_state(r: DVec3, v: DVec3) -> Self {
        let prograde = v.normalize();
        let normal = r.cross(v).normalize();
        let radial_out = prograde.cross(normal).normalize();
        Self { prograde, radial_out, normal }
    }
}

/// Burn directions relative to the current orbit
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BurnDir { Prograde, Retrograde, RadialOut, RadialIn, Normal, AntiNormal }

impl BurnDir {
    pub fn vector(self, f: &OrbitFrame) -> DVec3 {
        match self {
            BurnDir::Prograde => f.prograde,
            BurnDir::Retrograde => -f.prograde,
            BurnDir::RadialOut => f.radial_out,
            BurnDir::RadialIn => -f.radial_out,
            BurnDir::Normal => f.normal,
            BurnDir::AntiNormal => -f.normal,
        }
    }
}

#[derive(Clone, Debug)]
pub struct System {
    pub bodies: Vec<Body>,
    /// Simulated seconds since start
    pub time: f64,
    /// Longest integration sub-step (s). 1 s is plenty for low orbit.
    pub max_step: f64,
}

impl Default for System { fn default() -> Self { Self { bodies: Vec::new(), time: 0.0, max_step: 1.0 } } }

impl System {
    pub fn add(&mut self, b: Body) -> usize { self.bodies.push(b); self.bodies.len() - 1 }

    pub fn find(&self, name: &str) -> Option<usize> { self.bodies.iter().position(|b| b.name == name) }

    /// Gravitational acceleration at `pos`, from every massive body except `skip`
    pub fn gravity_at(&self, pos: DVec3, skip: usize) -> DVec3 {
        let mut a = DVec3::ZERO;
        for (j, b) in self.bodies.iter().enumerate() {
            if j == skip || b.mu == 0.0 { continue; }
            let d = b.pos - pos;
            let r2 = d.length_sq().max(1.0);
            a += d * (b.mu / (r2 * r2.sqrt()));
        }
        a
    }

    /// Put body `i` on a circular orbit around `parent` at `altitude` above its surface.
    /// `inclination` tilts the orbit away from the equator; `phase` is the angle along it.
    pub fn place_in_circular_orbit(&mut self, i: usize, parent: usize, altitude: f64, inclination: f64, phase: f64) {
        let p = &self.bodies[parent];
        let r = p.radius + altitude;
        let v = (p.mu / r).sqrt();
        // In the equatorial XZ plane, moving counter-clockwise seen from +Y (north)
        let dir = DVec3::new(phase.cos(), 0.0, -phase.sin());
        let vel_dir = DVec3::new(-phase.sin(), 0.0, -phase.cos());
        // Tilt around the line from the parent to the ascending node (the +X axis at phase 0)
        let pos = dir.rotate(DVec3::X, inclination) * r;
        let vel = vel_dir.rotate(DVec3::X, inclination) * v;
        let (ppos, pvel) = (p.pos, p.vel);
        let b = &mut self.bodies[i];
        b.parent = Some(parent);
        b.pos = ppos + pos;
        b.vel = pvel + vel;
        b.landed_on = None;
    }

    /// Position and velocity of `i` relative to its parent
    pub fn relative(&self, i: usize) -> Option<(DVec3, DVec3, &Body)> {
        let b = &self.bodies[i];
        let p = &self.bodies[b.parent?];
        Some((b.pos - p.pos, b.vel - p.vel, p))
    }

    pub fn elements(&self, i: usize) -> Option<Elements> {
        let (r, v, p) = self.relative(i)?;
        Some(Elements::from_state(r, v, p.mu))
    }

    pub fn orbit_frame(&self, i: usize) -> Option<OrbitFrame> {
        let (r, v, _) = self.relative(i)?;
        Some(OrbitFrame::from_state(r, v))
    }

    pub fn altitude(&self, i: usize) -> Option<f64> {
        let (r, _, p) = self.relative(i)?;
        Some(r.length() - p.radius)
    }

    /// Point the engine of `i` along a burn direction of its current orbit
    pub fn aim(&mut self, i: usize, dir: BurnDir, throttle: f64) {
        let Some(f) = self.orbit_frame(i) else { return };
        if let Some(e) = self.bodies[i].engine.as_mut() {
            e.direction = dir.vector(&f);
            e.throttle = throttle.clamp(0.0, 1.0);
        }
    }

    pub fn cut_engines(&mut self) {
        for b in &mut self.bodies { if let Some(e) = b.engine.as_mut() { e.throttle = 0.0; } }
    }

    fn accelerations(&self, out: &mut Vec<DVec3>) {
        out.clear();
        for (i, b) in self.bodies.iter().enumerate() {
            if b.fixed || b.landed_on.is_some() { out.push(DVec3::ZERO); continue; }
            let mut a = self.gravity_at(b.pos, i);
            if let (Some(route), Some(p)) = (b.route.as_ref().filter(|r| r.active), b.parent) {
                let pb = &self.bodies[p];
                a += route.command(b.pos - pb.pos, b.vel - pb.vel, a - self.gravity_at(pb.pos, p) * (!pb.fixed as u8 as f64), pb.mu);
            } else if let Some(e) = &b.engine {
                if e.throttle > 0.0 && b.mass > b.dry_mass && b.mass > 0.0 {
                    a += e.direction.normalize() * (e.max_thrust * e.throttle / b.mass);
                }
            }
            out.push(a);
        }
    }

    /// Advance the simulation by `dt` seconds (any size: it is split into sub-steps)
    pub fn step(&mut self, dt: f64) {
        if dt <= 0.0 { return; }
        let n = (dt / self.max_step).ceil().max(1.0) as usize;
        let h = dt / n as f64;
        let mut acc = Vec::with_capacity(self.bodies.len());
        self.accelerations(&mut acc);
        for _ in 0..n {
            // kick (half) + drift
            for (b, a) in self.bodies.iter_mut().zip(&acc) {
                if b.fixed || b.landed_on.is_some() { continue; }
                b.vel += *a * (h * 0.5);
                b.pos += b.vel * h;
            }
            self.burn_propellant(h);
            self.accelerations(&mut acc);
            // kick (half)
            for (b, a) in self.bodies.iter_mut().zip(&acc) {
                if b.fixed || b.landed_on.is_some() { continue; }
                b.vel += *a * (h * 0.5);
            }
            self.collide();
            self.advance_routes();
            self.time += h;
        }
        self.ride_along();
    }

    fn advance_routes(&mut self) {
        for i in 0..self.bodies.len() {
            let Some(p) = self.bodies[i].parent else { continue };
            let rel = self.bodies[i].pos - self.bodies[p].pos;
            if let Some(route) = self.bodies[i].route.as_mut() { route.advance(rel); }
        }
    }

    /// Put body `i` on any orbit around `parent`, given periapsis/apoapsis altitudes above the surface
    #[allow(clippy::too_many_arguments)]
    pub fn set_orbit(&mut self, i: usize, parent: usize, peri_alt: f64, apo_alt: f64, inclination: f64,
                     lan: f64, arg_periapsis: f64, true_anomaly: f64) {
        let p = &self.bodies[parent];
        let (r, v) = state_from_orbit(p.mu, p.radius + peri_alt, p.radius + apo_alt, inclination, lan, arg_periapsis, true_anomaly);
        let (pp, pv) = (p.pos, p.vel);
        let b = &mut self.bodies[i];
        b.parent = Some(parent);
        b.pos = pp + r;
        b.vel = pv + v;
        b.landed_on = None;
    }

    /// Add an instant velocity change (m/s) along a burn direction: free, no engine needed
    pub fn kick(&mut self, i: usize, dir: BurnDir, dv: f64) {
        if let Some(f) = self.orbit_frame(i) {
            self.bodies[i].vel += dir.vector(&f) * dv;
            self.bodies[i].landed_on = None;
        }
    }

    fn burn_propellant(&mut self, h: f64) {
        for b in &mut self.bodies {
            let Some(e) = b.engine.as_mut() else { continue };
            if e.throttle <= 0.0 || e.unlimited { continue; }
            b.mass = (b.mass - e.mass_flow() * e.throttle * h).max(b.dry_mass);
            if b.mass <= b.dry_mass { e.throttle = 0.0; }
        }
    }

    /// Ships that fall below a surface stop there and stay attached to that body
    fn collide(&mut self) {
        for i in 0..self.bodies.len() {
            if self.bodies[i].mu != 0.0 || self.bodies[i].landed_on.is_some() { continue; }
            for j in 0..self.bodies.len() {
                if i == j || self.bodies[j].mu == 0.0 { continue; }
                let d = self.bodies[i].pos - self.bodies[j].pos;
                let r = self.bodies[j].radius;
                if d.length() < r {
                    let (pp, pv) = (self.bodies[j].pos, self.bodies[j].vel);
                    let b = &mut self.bodies[i];
                    b.pos = pp + d.normalize() * r;
                    b.vel = pv;
                    b.landed_on = Some(j);
                    if let Some(e) = b.engine.as_mut() { e.throttle = 0.0; }
                    break;
                }
            }
        }
    }

    fn ride_along(&mut self) {
        for i in 0..self.bodies.len() {
            let Some(j) = self.bodies[i].landed_on else { continue };
            let (pv, ppos, r) = (self.bodies[j].vel, self.bodies[j].pos, self.bodies[j].radius);
            let b = &mut self.bodies[i];
            b.vel = pv;
            b.pos = ppos + (b.pos - ppos).normalize() * r;
        }
    }

    /// Where `i` will be over the next `duration` seconds, relative to its parent,
    /// with engines off. Used to draw the orbit line.
    pub fn predict(&self, i: usize, duration: f64, points: usize) -> Vec<DVec3> {
        let mut sim = self.clone();
        sim.cut_engines();
        for b in &mut sim.bodies { b.route = None; }
        let Some(parent) = sim.bodies[i].parent else { return Vec::new() };
        let dt = duration / points.max(1) as f64;
        let mut out = Vec::with_capacity(points + 1);
        out.push(sim.bodies[i].pos - sim.bodies[parent].pos);
        for _ in 0..points {
            sim.step(dt);
            out.push(sim.bodies[i].pos - sim.bodies[parent].pos);
            if sim.bodies[i].landed_on.is_some() { break; }
        }
        out
    }

    /// The Earth-Moon scene the ship demo uses: Earth pinned at the origin, the Moon on
    /// its orbit, and one ship in a 400 km orbit. Returns the system and the ship index.
    pub fn earth_moon_ship() -> (System, usize) {
        let mut s = System::default();
        let mut earth = Body::planet("Earth", EARTH_MU, EARTH_RADIUS);
        earth.fixed = true;
        let earth = s.add(earth);
        let moon = s.add(Body::planet("Moon", MOON_MU, MOON_RADIUS));
        s.place_in_circular_orbit(moon, earth, MOON_DISTANCE - EARTH_RADIUS, 5.14f64.to_radians(), 2.2);
        let mut engine = Engine::new(20_000.0, 320.0);
        engine.unlimited = true;
        let ship = s.add(Body::ship("Ship", 12_000.0, 8_000.0, engine));
        s.place_in_circular_orbit(ship, earth, 400_000.0, 51.6f64.to_radians(), 0.0);
        (s, ship)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::{PI, TAU};

    fn earth_and_ship(alt: f64, incl: f64) -> (System, usize, usize) {
        let mut s = System::default();
        let mut e = Body::planet("Earth", EARTH_MU, EARTH_RADIUS);
        e.fixed = true;
        let earth = s.add(e);
        let ship = s.add(Body::ship("Ship", 12_000.0, 8_000.0, Engine::new(20_000.0, 320.0)));
        s.place_in_circular_orbit(ship, earth, alt, incl, 0.0);
        (s, earth, ship)
    }

    #[test]
    fn circular_orbit_closes_after_one_period() {
        let (mut s, _, ship) = earth_and_ship(400_000.0, 0.3);
        let el = s.elements(ship).unwrap();
        // 400 km above a 6371 km Earth: 2 pi sqrt(a^3 / mu) = 92.4 minutes
        assert!((el.period - 5544.86).abs() < 0.1, "period {}", el.period);
        assert!(el.e < 1e-9, "e {}", el.e);
        assert!((el.inclination - 0.3).abs() < 1e-9);
        let start = s.bodies[ship].pos;
        s.step(el.period);
        let miss = (s.bodies[ship].pos - start).length();
        assert!(miss < 50.0, "ended {miss} m from where it started");
    }

    #[test]
    fn energy_stays_put_over_many_orbits() {
        let (mut s, _, ship) = earth_and_ship(400_000.0, 0.0);
        let e0 = s.elements(ship).unwrap().energy;
        let period = s.elements(ship).unwrap().period;
        for _ in 0..20 { s.step(period); }
        let e1 = s.elements(ship).unwrap().energy;
        assert!(((e1 - e0) / e0).abs() < 1e-6, "energy drifted {e0} -> {e1}");
        assert!((s.altitude(ship).unwrap() - 400_000.0).abs() < 100.0);
    }

    #[test]
    fn elements_match_textbook_ellipse() {
        // Periapsis 7000 km at 8 km/s: e = r v^2 / mu - 1
        let r = DVec3::new(7.0e6, 0.0, 0.0);
        let v = DVec3::new(0.0, 0.0, -8000.0);
        let el = Elements::from_state(r, v, EARTH_MU);
        let e = 7.0e6 * 8000.0f64.powi(2) / EARTH_MU - 1.0;
        assert!((el.e - e).abs() < 1e-9);
        assert!((el.periapsis - 7.0e6).abs() < 1e-3);
        assert!((el.apoapsis - 7.0e6 * (1.0 + e) / (1.0 - e)).abs() < 1e-2);
        assert!(el.true_anomaly.abs() < 1e-6);
    }

    #[test]
    fn engine_obeys_rocket_equation_and_runs_dry() {
        let mut s = System::default();
        let ship = s.add(Body::ship("Ship", 12_000.0, 8_000.0, Engine::new(20_000.0, 320.0)));
        let expected = s.bodies[ship].delta_v_left();
        s.bodies[ship].engine.as_mut().unwrap().direction = DVec3::X;
        s.bodies[ship].engine.as_mut().unwrap().throttle = 1.0;
        // 4000 kg of propellant at ~6.37 kg/s lasts ~628 s; run longer to check cut-off
        s.max_step = 0.05;
        s.step(1000.0);
        let b = &s.bodies[ship];
        assert_eq!(b.mass, b.dry_mass);
        assert_eq!(b.engine.as_ref().unwrap().throttle, 0.0);
        let dv = b.vel.length();
        assert!(((dv - expected) / expected).abs() < 1e-3, "got {dv}, rocket equation says {expected}");
        assert!((expected - 1272.4).abs() < 1.0);
    }

    #[test]
    fn prograde_burn_raises_the_far_side() {
        let (mut s, _, ship) = earth_and_ship(400_000.0, 0.0);
        let before = s.elements(ship).unwrap();
        // 20 s at 20 kN on 12 t is about 33 m/s
        s.max_step = 0.1;
        for _ in 0..200 { s.aim(ship, BurnDir::Prograde, 1.0); s.step(0.1); }
        s.cut_engines();
        let after = s.elements(ship).unwrap();
        assert!(after.apoapsis - before.apoapsis > 100_000.0, "apoapsis only rose {}", after.apoapsis - before.apoapsis);
        assert!((after.periapsis - before.periapsis).abs() < 5_000.0);
        assert!(after.period > before.period);
    }

    #[test]
    fn hohmann_transfer_reaches_geostationary_altitude() {
        let (mut s, _, ship) = earth_and_ship(400_000.0, 0.0);
        let r1 = EARTH_RADIUS + 400_000.0;
        let r2 = 42_164_000.0;
        let at = (r1 + r2) / 2.0;
        // Impulsive burn: add the vis-viva difference along prograde
        let dv1 = (EARTH_MU * (2.0 / r1 - 1.0 / at)).sqrt() - (EARTH_MU / r1).sqrt();
        let f = s.orbit_frame(ship).unwrap();
        s.bodies[ship].vel += f.prograde * dv1;
        s.max_step = 2.0;
        s.step(PI * (at * at * at / EARTH_MU).sqrt());
        let r = s.relative(ship).unwrap().0.length();
        assert!(((r - r2) / r2).abs() < 1e-3, "arrived at {r} m, wanted {r2}");
    }

    #[test]
    fn ship_follows_a_moving_parent() {
        // Galilean check: give Earth (and the ship with it) 30 km/s; the orbit around Earth must not care
        let (mut s, earth, ship) = earth_and_ship(400_000.0, 0.5);
        s.bodies[earth].fixed = false;
        let drift = DVec3::new(30_000.0, 0.0, 0.0);
        s.bodies[earth].vel += drift;
        s.bodies[ship].vel += drift;
        let el0 = s.elements(ship).unwrap();
        s.step(el0.period * 3.0);
        let el = s.elements(ship).unwrap();
        assert!(el.e < 1e-6 && (el.a - el0.a).abs() < 50.0);
        assert!((s.bodies[earth].pos.x - 30_000.0 * el0.period * 3.0).abs() < 1.0);
    }

    #[test]
    fn moon_tugs_and_ship_lands_when_it_falls() {
        let (mut s, ship) = System::earth_moon_ship();
        let moon = s.find("Moon").unwrap();
        let el = s.elements(moon).unwrap();
        assert!((el.period / 86_400.0 - 27.4).abs() < 0.3, "moon period {} days", el.period / 86_400.0);
        // A hard retrograde burn drops the ship into the atmosphere-free Earth
        s.max_step = 0.5;
        for _ in 0..4000 { s.aim(ship, BurnDir::Retrograde, 1.0); s.step(0.5); if s.bodies[ship].landed_on.is_some() { break; } }
        s.cut_engines();
        s.step(4000.0);
        assert_eq!(s.bodies[ship].landed_on, Some(0));
        assert!(s.altitude(ship).unwrap().abs() < 1.0);
        let _ = TAU;
    }

    #[test]
    fn unlimited_engine_never_runs_dry() {
        let (mut s, ship) = System::earth_moon_ship();
        let m0 = s.bodies[ship].mass;
        assert!(s.bodies[ship].delta_v_left().is_infinite());
        for _ in 0..3000 { s.aim(ship, BurnDir::Prograde, 1.0); s.step(1.0); }
        assert_eq!(s.bodies[ship].mass, m0);
        // 3000 s at 1.67 m/s^2 is ~5 km/s: far past what the tank held, and now on an escape path
        assert!(s.elements(ship).unwrap().e > 0.9);
    }

    #[test]
    fn orbit_from_elements_round_trips() {
        let (mut s, _, ship) = earth_and_ship(400_000.0, 0.0);
        let (peri, apo, inc, lan, argp, nu) = (300_000.0, 2_000_000.0, 0.7, 1.1, 2.3, 4.0);
        s.set_orbit(ship, 0, peri, apo, inc, lan, argp, nu);
        let el = s.elements(ship).unwrap();
        assert!((el.periapsis - EARTH_RADIUS - peri).abs() < 1e-3);
        assert!((el.apoapsis - EARTH_RADIUS - apo).abs() < 1e-3);
        for (got, want) in [(el.inclination, inc), (el.lan, lan), (el.arg_periapsis, argp), (el.true_anomaly, nu)] {
            assert!((got - want).abs() < 1e-9, "{got} vs {want}");
        }
    }

    #[test]
    fn autopilot_flies_a_drawn_square() {
        // A square route around Earth at 1000 km: corners are far off any natural orbit
        let (mut s, _, ship) = earth_and_ship(1_000_000.0, 0.0);
        let r = EARTH_RADIUS + 1_000_000.0;
        let corners: Vec<DVec3> = (0..4).map(|k| {
            let a = k as f64 * TAU / 4.0;
            DVec3::new(a.cos(), 0.0, -a.sin()) * (r * std::f64::consts::SQRT_2)
        }).collect();
        // densify the edges like a hand-drawn line
        let mut pts = Vec::new();
        for k in 0..4 {
            let (a, b) = (corners[k], corners[(k + 1) % 4]);
            for j in 0..20 { pts.push(a + (b - a) * (j as f64 / 20.0)); }
        }
        let mut route = Route::new(pts.clone());
        route.speed = 6000.0;
        route.next = 1;
        s.place_in_circular_orbit(ship, 0, 1_000_000.0 * 1.0, 0.0, TAU / 8.0);
        s.bodies[ship].pos = pts[0];
        s.bodies[ship].route = Some(route);
        s.max_step = 0.5;
        let mut worst: f64 = 0.0;
        let mut laps_seen = 0;
        let mut last_next = 1;
        for step in 0..(6 * 3600) {
            s.step(1.0);
            let rr = s.relative(ship).unwrap().0;
            let next = s.bodies[ship].route.as_ref().unwrap().next;
            if next < last_next { laps_seen += 1; }
            last_next = next;
            if step > 600 {
                let d = pts.iter().enumerate().map(|(k, a)| {
                    let b = pts[(k + 1) % pts.len()];
                    let seg = b - *a;
                    let t = ((rr - *a).dot(seg) / seg.length_sq()).clamp(0.0, 1.0);
                    (rr - (*a + seg * t)).length()
                }).fold(f64::INFINITY, f64::min);
                worst = worst.max(d);
            }
        }
        assert!(laps_seen >= 2, "only {laps_seen} laps");
        eprintln!("worst deviation {worst:.0} m"); assert!(worst < 60_000.0, "strayed {worst} m from the route");
        assert!(s.bodies[ship].landed_on.is_none());
    }

    #[test]
    fn prediction_draws_a_closed_loop() {
        let (s, _, ship) = earth_and_ship(400_000.0, 0.2);
        let period = s.elements(ship).unwrap().period;
        let path = s.predict(ship, period, 256);
        assert_eq!(path.len(), 257);
        assert!((path[0] - path[256]).length() < 100.0);
    }
}
