//! Light cues: a screen used as a light that changes over time, such as the
//! flash and fade of an explosion lighting the inside of the set.
//!
//! Cues are pure functions of time, so every screen and every take plays
//! the same thing, and a cue can be scrubbed or locked to film timecode.

use glam::Vec3;
use serde::{Deserialize, Serialize};

/// Linear RGB light colour. Values above 1 are allowed (an explosion is
/// brighter than white) and get clipped by the output stage.
pub type Rgb = Vec3;

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Key {
    pub t: f32,
    pub color: Rgb,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Cue {
    /// Hold one colour.
    Solid { color: Rgb },
    /// Fade between keyframes, holding the last one at the end.
    Keys { keys: Vec<Key> },
    /// Fast white flash, burning orange, decay to embers, with flicker.
    Explosion { peak: f32, duration: f32, seed: u32 },
    /// Smooth sine pulse, like a warning lamp.
    Pulse { color: Rgb, hz: f32 },
    /// Hard on/off.
    Strobe { color: Rgb, hz: f32, duty: f32 },
    /// Irregular warm flicker, like a fire or a damaged light.
    Fire { color: Rgb, seed: u32 },
}

impl Cue {
    /// How long the cue runs; `None` loops forever.
    pub fn duration(&self) -> Option<f32> {
        match self {
            Cue::Explosion { duration, .. } => Some(*duration),
            Cue::Keys { keys } => keys.last().map(|k| k.t),
            _ => None,
        }
    }

    /// Colour at `t` seconds after the cue started. Before it starts: black.
    pub fn sample(&self, t: f32) -> Rgb {
        if t < 0.0 {
            return Vec3::ZERO;
        }
        match self {
            Cue::Solid { color } => *color,
            Cue::Keys { keys } => sample_keys(keys, t),
            Cue::Pulse { color, hz } => {
                *color * (0.5 - 0.5 * (t * hz * std::f32::consts::TAU).cos())
            }
            Cue::Strobe { color, hz, duty } => {
                if (t * hz).fract() < *duty {
                    *color
                } else {
                    Vec3::ZERO
                }
            }
            Cue::Fire { color, seed } => *color * (0.65 + 0.35 * noise(t * 9.0, *seed)),
            Cue::Explosion { peak, duration, seed } => explosion(t, *peak, *duration, *seed),
        }
    }
}

fn sample_keys(keys: &[Key], t: f32) -> Rgb {
    match keys {
        [] => Vec3::ZERO,
        [only] => only.color,
        _ => {
            if t <= keys[0].t {
                return keys[0].color;
            }
            for w in keys.windows(2) {
                if t <= w[1].t {
                    let span = (w[1].t - w[0].t).max(1e-6);
                    return w[0].color.lerp(w[1].color, (t - w[0].t) / span);
                }
            }
            keys.last().unwrap().color
        }
    }
}

fn explosion(t: f32, peak: f32, duration: f32, seed: u32) -> Rgb {
    if t > duration {
        return Vec3::ZERO;
    }
    let white = Vec3::new(1.0, 0.95, 0.85);
    let orange = Vec3::new(1.0, 0.45, 0.1);
    let ember = Vec3::new(0.6, 0.12, 0.02);
    // 40 ms attack, then the colour cools as the brightness falls.
    let attack = 0.04;
    let (color, level) = if t < attack {
        (white, t / attack)
    } else {
        let u = (t - attack) / (duration - attack).max(1e-3);
        let color = if u < 0.25 {
            white.lerp(orange, u / 0.25)
        } else {
            orange.lerp(ember, ((u - 0.25) / 0.75).min(1.0))
        };
        (color, (-(u * 5.0)).exp() * (1.0 - u))
    };
    // Flicker grows as the fire dies down.
    let flicker = 1.0 - 0.4 * (t / duration) * noise(t * 14.0, seed);
    color * (peak * level * flicker)
}

/// Smooth value noise in 0..1, deterministic per seed.
pub fn noise(x: f32, seed: u32) -> f32 {
    let i = x.floor();
    let f = x - i;
    let a = hash(i as i32 as u32, seed);
    let b = hash(i as i32 as u32 + 1, seed);
    let s = f * f * (3.0 - 2.0 * f);
    a + (b - a) * s
}

fn hash(n: u32, seed: u32) -> f32 {
    let mut h = n.wrapping_mul(0x9E37_79B9) ^ seed.wrapping_mul(0x85EB_CA6B);
    h ^= h >> 16;
    h = h.wrapping_mul(0x7FEB_352D);
    h ^= h >> 15;
    (h & 0x00FF_FFFF) as f32 / 0x00FF_FFFF as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn explosion_flashes_then_dies() {
        let c = Cue::Explosion { peak: 3.0, duration: 2.5, seed: 7 };
        let at = |t| c.sample(t).max_element();
        assert_eq!(at(-0.1), 0.0);
        assert!(at(0.05) > 2.0, "flash should be bright: {}", at(0.05));
        assert!(at(1.0) < at(0.1));
        assert!(at(2.4) < 0.05);
        assert_eq!(at(3.0), 0.0);
        // Same seed, same light, every take.
        assert_eq!(c.sample(0.7), c.sample(0.7));
    }

    #[test]
    fn keys_interpolate_and_hold() {
        let c = Cue::Keys {
            keys: vec![
                Key { t: 0.0, color: Vec3::ZERO },
                Key { t: 2.0, color: Vec3::ONE },
            ],
        };
        assert!(c.sample(1.0).abs_diff_eq(Vec3::splat(0.5), 1e-6));
        assert_eq!(c.sample(5.0), Vec3::ONE);
    }

    #[test]
    fn noise_stays_in_range() {
        for i in 0..1000 {
            let n = noise(i as f32 * 0.137, 3);
            assert!((0.0..=1.0).contains(&n));
        }
    }
}
