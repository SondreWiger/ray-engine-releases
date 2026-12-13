//! Runs the ship demo rig on a fake Mac with six external monitors and draws
//! what every screen would show, using a tiny CPU ray tracer in place of the
//! engine's renderer. Every pixel's ray comes from the stage's own matrices,
//! so the picture checks the window maths.
//!
//!     cargo run --release --example fake_rig -- out.ppm
//!
//! Output, top to bottom: the four windows from the ship in low orbit, with
//! the two ceiling lights' colours; the identify pattern on all displays; and
//! an explosion cue fired from the port side, sampled every 0.1 s.

use glam::{DVec3, Quat, Vec3};
use ray_stage::{DisplayProvider, FakeDisplays, Output, Rig, ScreenView, SetPose, Stage};
use std::io::Write;

const EARTH_R: f64 = 6.371e6;
const ALTITUDE: f64 = 400e3;
const GM: f64 = 3.986_004_418e14;

fn main() {
    let path = std::env::args().nth(1).unwrap_or_else(|| "fake_rig.ppm".into());
    let mut stage = Stage::new(Rig::ship_demo(), FakeDisplays::laptop_plus(6).displays());

    println!("{}", stage.command("displays", 0.0).unwrap());
    stage.command("identify on", 0.0).unwrap();
    let identify = stage.frame(0.0, SetPose::IDENTITY);
    stage.command("identify off", 0.0).unwrap();
    // The operator reads the numbers off the real screens and binds them.
    for (n, name) in ["forward", "port", "aft", "starboard", "ceiling_fwd", "ceiling_aft"]
        .iter()
        .enumerate()
    {
        println!("{}", stage.command(&format!("bind {name} {}", n + 2), 0.0).unwrap());
    }
    println!("{}", stage.command("status", 0.0).unwrap());

    let r = EARTH_R + ALTITUDE;
    let period = std::f64::consts::TAU * (r * r * r / GM).sqrt();
    println!("circular orbit at {} km: {:.1} min per lap", ALTITUDE / 1e3, period / 60.0);
    let ship = ship_pose(r);
    let sun = Vec3::new(0.5, 0.45, 0.75).normalize();

    let (w, h) = (320usize, 180usize);
    let gap = 12usize;
    let width = 4 * (w + gap) + 2 * (w / 2 + gap) + gap;
    let strip_h = 24;
    let explosion_rows = 6;
    let height = gap + h + gap + 40 + gap + h / 2 + gap + explosion_rows * (strip_h + 4) + gap;
    let mut img = Image::new(width, height, [18, 18, 22]);

    // Row 1: windows in cockpit order, then the two light panels.
    let frame = stage.frame(0.0, ship);
    let mut x = gap;
    for name in ["port", "forward", "starboard", "aft"] {
        let d = frame.iter().find(|d| d.screen.as_deref() == Some(name)).unwrap();
        if let Output::Render { view } = &d.output {
            for py in 0..h {
                for px in 0..w {
                    let nx = (px as f32 + 0.5) / w as f32 * 2.0 - 1.0;
                    let ny = 1.0 - (py as f32 + 0.5) / h as f32 * 2.0;
                    img.set(x + px, gap + py, tonemap(shade(view, nx, ny, sun)));
                }
            }
        }
        x += w + gap;
    }
    for name in ["ceiling_fwd", "ceiling_aft"] {
        let d = frame.iter().find(|d| d.screen.as_deref() == Some(name)).unwrap();
        if let Output::AverageOf { view } = &d.output {
            let c = average(view, sun);
            println!("{name}: world light {:.3} {:.3} {:.3}", c.x, c.y, c.z);
            img.fill(x, gap, w / 2, h, tonemap(c * 8.0));
        }
        x += w / 2 + gap;
    }

    // Row 2: identify pattern, one swatch per display, laptop first.
    let y2 = gap + h + gap + 40;
    for (i, d) in identify.iter().enumerate() {
        if let Output::Identify { number, color } = d.output {
            let x0 = gap + i * ((width - gap) / identify.len());
            let sw = (width - gap) / identify.len() - gap;
            img.fill(x0, y2, sw, h / 2, tonemap(color));
            img.digit(number, x0 + sw / 2 - 15, y2 + h / 4 - 25, 10, [255, 255, 255]);
        }
    }

    // Row 3: explosion from the port side, each screen one strip, 0..2.5 s.
    stage.command("cue all explosion from port stagger 0.15", 0.0).unwrap();
    let y3 = y2 + h / 2 + gap;
    let order = ["port", "forward", "aft", "starboard", "ceiling_fwd", "ceiling_aft"];
    let steps = (width - 2 * gap) / 6;
    for step in 0..steps {
        let t = step as f32 / steps as f32 * 2.8;
        let f = stage.frame(t, ship);
        for (row, name) in order.iter().enumerate() {
            let d = f.iter().find(|d| d.screen.as_deref() == Some(*name)).unwrap();
            if let Output::Fill { color } = d.output {
                img.fill(gap + step * 6, y3 + row * (strip_h + 4), 6, strip_h, tonemap(color));
            }
        }
    }

    img.save(&path).unwrap();
    println!("wrote {path} ({width}x{height})");
}

/// Ship in a circular orbit over the equator, flying along +Z, with its
/// port side turned down to the Earth and the nose dipped 20 degrees.
fn ship_pose(r: f64) -> SetPose {
    let nadir = Vec3::NEG_X;
    let velocity = Vec3::Z;
    let dip = 20f32.to_radians();
    let forward = (velocity * dip.cos() + nadir * dip.sin()).normalize();
    let port = (nadir - forward * nadir.dot(forward)).normalize();
    // Set axes: +X starboard, +Y up, -Z forward.
    let x = -port;
    let z = -forward;
    let y = z.cross(x);
    SetPose {
        position: DVec3::new(r, 0.0, 0.0),
        rotation: Quat::from_mat3(&glam::Mat3::from_cols(x, y, z)),
    }
}

/// Radiance seen along the screen ray at ndc (nx, ny).
fn shade(view: &ScreenView, nx: f32, ny: f32, sun: Vec3) -> Vec3 {
    let dir = view.ray(nx, ny).as_dvec3();
    let o = view.eye;
    // Ray vs Earth sphere at the origin, in f64.
    let b = o.dot(dir);
    let c = o.length_squared() - EARTH_R * EARTH_R;
    let disc = b * b - c;
    if disc > 0.0 && -b - disc.sqrt() > 0.0 {
        let t = -b - disc.sqrt();
        let n = (o + dir * t).normalize().as_vec3();
        let lit = n.dot(sun).max(0.0);
        let land = fbm(n * 6.0) > 0.55;
        let cloud = ((fbm(n * 14.0 + 3.0) - 0.5) * 3.0).clamp(0.0, 1.0);
        let ground = if land { Vec3::new(0.25, 0.3, 0.12) } else { Vec3::new(0.02, 0.08, 0.22) };
        let surface = ground.lerp(Vec3::splat(0.9), cloud);
        // Thin blue haze toward the limb.
        let limb = 1.0 - n.dot(-dir.as_vec3()).clamp(0.0, 1.0);
        let haze = Vec3::new(0.25, 0.45, 1.0) * limb.powi(3) * 0.6;
        return (surface + haze) * lit + Vec3::new(0.01, 0.008, 0.004) * (1.0 - lit);
    }
    // Missed: atmosphere glow near the limb, then sun and stars.
    let closest = (o - dir * b).length() - EARTH_R;
    let mut col = Vec3::ZERO;
    if b < 0.0 && closest < 120e3 {
        let g = (1.0 - closest / 120e3).clamp(0.0, 1.0) as f32;
        let towards_sun = (o - dir * b).normalize().as_vec3().dot(sun).max(0.0);
        col += Vec3::new(0.2, 0.45, 1.0) * g.powi(2) * towards_sun;
    }
    let d = dir.as_vec3();
    let s = d.dot(sun);
    if s > 0.9995 {
        col += Vec3::splat(40.0);
    } else {
        col += Vec3::new(1.0, 0.9, 0.7) * ((s - 0.98).max(0.0) * 30.0).powi(2);
    }
    col + star(d)
}

fn star(d: Vec3) -> Vec3 {
    let cell = (d * 220.0).floor();
    let h = hash3(cell);
    if h > 0.992 {
        let center = (cell + 0.5) / 220.0;
        let dist = (d - center.normalize() * d.length()).length() * 220.0;
        Vec3::splat(((0.5 - dist) * 2.0).clamp(0.0, 1.0) * (h - 0.992) * 120.0)
    } else {
        Vec3::ZERO
    }
}

fn average(view: &ScreenView, sun: Vec3) -> Vec3 {
    let n = 24;
    let mut sum = Vec3::ZERO;
    for y in 0..n {
        for x in 0..n {
            let nx = (x as f32 + 0.5) / n as f32 * 2.0 - 1.0;
            let ny = (y as f32 + 0.5) / n as f32 * 2.0 - 1.0;
            sum += shade(view, nx, ny, sun).min(Vec3::splat(4.0));
        }
    }
    sum / (n * n) as f32
}

fn hash3(p: Vec3) -> f32 {
    let mut h = (p.x as i32 as u32).wrapping_mul(0x8da6_b343)
        ^ (p.y as i32 as u32).wrapping_mul(0xd816_3841)
        ^ (p.z as i32 as u32).wrapping_mul(0xcb1a_b31f);
    h ^= h >> 13;
    h = h.wrapping_mul(0x5bd1_e995);
    h ^= h >> 15;
    (h & 0xFFFFFF) as f32 / 0xFFFFFF as f32
}

fn vnoise(p: Vec3) -> f32 {
    let i = p.floor();
    let f = p - i;
    let s = f * f * (Vec3::splat(3.0) - 2.0 * f);
    let mut v = 0.0;
    for c in 0..8 {
        let o = Vec3::new((c & 1) as f32, ((c >> 1) & 1) as f32, ((c >> 2) & 1) as f32);
        let w = Vec3::ONE - o + (2.0 * o - Vec3::ONE) * s;
        v += hash3(i + o) * w.x * w.y * w.z;
    }
    v
}

fn fbm(p: Vec3) -> f32 {
    (0..4).map(|o| vnoise(p * 2f32.powi(o)) * 0.5f32.powi(o + 1)).sum::<f32>() / 0.9375
}

fn tonemap(c: Vec3) -> [u8; 3] {
    let m = |v: f32| ((1.0 - (-v.max(0.0) * 1.5).exp()).powf(1.0 / 2.2) * 255.0) as u8;
    [m(c.x), m(c.y), m(c.z)]
}

struct Image {
    w: usize,
    h: usize,
    px: Vec<[u8; 3]>,
}

impl Image {
    fn new(w: usize, h: usize, bg: [u8; 3]) -> Self {
        Self { w, h, px: vec![bg; w * h] }
    }
    fn set(&mut self, x: usize, y: usize, c: [u8; 3]) {
        if x < self.w && y < self.h {
            self.px[y * self.w + x] = c;
        }
    }
    fn fill(&mut self, x: usize, y: usize, w: usize, h: usize, c: [u8; 3]) {
        for yy in y..y + h {
            for xx in x..x + w {
                self.set(xx, yy, c);
            }
        }
    }
    /// One digit from a 3x5 bitmap font, `scale` pixels per cell.
    fn digit(&mut self, n: usize, x: usize, y: usize, scale: usize, c: [u8; 3]) {
        const F: [u16; 10] = [
            0b111_101_101_101_111, 0b010_110_010_010_111, 0b111_001_111_100_111,
            0b111_001_111_001_111, 0b101_101_111_001_001, 0b111_100_111_001_111,
            0b111_100_111_101_111, 0b111_001_010_010_010, 0b111_101_111_101_111,
            0b111_101_111_001_111,
        ];
        let bits = F[n % 10];
        for row in 0..5 {
            for col in 0..3 {
                if bits >> (14 - (row * 3 + col)) & 1 == 1 {
                    self.fill(x + col * scale, y + row * scale, scale, scale, c);
                }
            }
        }
    }
    fn save(&self, path: &str) -> std::io::Result<()> {
        let mut f = std::io::BufWriter::new(std::fs::File::create(path)?);
        write!(f, "P6\n{} {}\n255\n", self.w, self.h)?;
        for p in &self.px {
            f.write_all(p)?;
        }
        Ok(())
    }
}
