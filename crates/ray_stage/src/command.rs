//! A small line-based command language for running the stage from the Mac:
//! typed in the editor's console, sent over a socket by a lighting desk
//! bridge, or played from a script for a take.
//!
//! ```text
//! identify on|off              show numbers on every display
//! displays                     list connected displays and their numbers
//! bind <screen> <n|key>        show <screen> on display number n
//! eye <x> <y> <z>              viewer / film-camera position, metres
//! window <target>              screen becomes a window into the world
//! camera <target> <fov>        screen shows a fixed lens, vertical fov
//! light <target> <r g b|#hex>  screen is a flat light
//! worldlight <target>          screen throws the world's light through it
//! off <target>                 black
//! cue <target> <name> [from <screen>] [stagger <s/m>]
//!                              names: explosion, pulse, alarm, strobe, fire
//! status                       problems with the rig, if any
//! ```
//! `<target>` is a screen name or `all`.

use crate::cue::Cue;
use crate::stage::{Role, RigIssue, Stage};
use glam::Vec3;

pub fn run(stage: &mut Stage, line: &str, now: f32) -> Result<String, String> {
    let words: Vec<&str> = line.split_whitespace().collect();
    let arg = |i: usize| words.get(i).copied().ok_or_else(|| format!("'{line}': missing argument"));
    let num = |i: usize| -> Result<f32, String> {
        arg(i)?.parse::<f32>().map_err(|_| format!("'{}' is not a number", words[i]))
    };
    match words.first().copied() {
        None => Ok(String::new()),
        Some("identify") => {
            stage.identify = match arg(1)? {
                "on" => true,
                "off" => false,
                x => return Err(format!("identify on or off, not '{x}'")),
            };
            Ok(format!("identify {}", arg(1)?))
        }
        Some("displays") => Ok(stage
            .displays
            .iter()
            .enumerate()
            .map(|(i, d)| {
                let bound = stage
                    .rig
                    .screens
                    .iter()
                    .find(|s| s.display.as_ref() == Some(&d.key))
                    .map(|s| format!(" -> {}", s.name))
                    .unwrap_or_default();
                let amb = if d.ambiguous { " (ambiguous)" } else { "" };
                format!(
                    "{}: {} {} {}x{}{}{}",
                    i + 1, d.key, d.name, d.pixels[0], d.pixels[1], amb, bound
                )
            })
            .collect::<Vec<_>>()
            .join("\n")),
        Some("bind") => {
            let screen = arg(1)?.to_string();
            let key = stage.display_by_ref(arg(2)?)?;
            // One display shows one screen: unbind whoever had it.
            for s in stage.rig.screens.iter_mut() {
                if s.display.as_ref() == Some(&key) {
                    s.display = None;
                }
            }
            let s = stage.screen_mut(&screen).ok_or_else(|| format!("no screen called '{screen}'"))?;
            s.display = Some(key.clone());
            Ok(format!("{screen} -> {key}"))
        }
        Some("eye") => {
            stage.rig.eye = Vec3::new(num(1)?, num(2)?, num(3)?);
            Ok(format!("eye at {}", stage.rig.eye))
        }
        Some(cmd @ ("window" | "camera" | "light" | "worldlight" | "off")) => {
            let role = match cmd {
                "window" => Role::Window,
                "camera" => Role::Camera { fov_deg: num(2)? },
                "light" => Role::Light { color: color(&words[2..])? },
                "worldlight" => Role::WorldLight,
                _ => Role::Off,
            };
            let targets = stage.targets(arg(1)?)?;
            for t in &targets {
                stage.screen_mut(t).unwrap().role = role.clone();
            }
            Ok(format!("{cmd}: {}", targets.join(", ")))
        }
        Some("cue") => {
            let targets = stage.targets(arg(1)?)?;
            let cue = named_cue(arg(2)?, now)?;
            let mut origin = None;
            let mut stagger = 0.15;
            let mut i = 3;
            while i < words.len() {
                match words[i] {
                    "from" => {
                        let n = arg(i + 1)?;
                        let s = stage
                            .rig
                            .screens
                            .iter()
                            .find(|s| s.name == n)
                            .ok_or_else(|| format!("no screen called '{n}'"))?;
                        origin = Some(s.placement.center);
                    }
                    "stagger" => stagger = num(i + 1)?,
                    x => return Err(format!("unknown cue option '{x}'")),
                }
                i += 2;
            }
            stage.trigger_cue(&targets, cue, now, origin, stagger);
            Ok(format!("cue {} on {}", words[2], targets.join(", ")))
        }
        Some("status") => {
            let issues = stage.issues();
            if issues.is_empty() {
                return Ok("rig ok".into());
            }
            Ok(issues
                .iter()
                .map(|i| match i {
                    RigIssue::Unbound { screen } => format!("{screen}: no display bound"),
                    RigIssue::Missing { screen, display } => {
                        format!("{screen}: display {display} is not connected")
                    }
                    RigIssue::Ambiguous { screen, display } => format!(
                        "{screen}: {display} has no serial number; check with 'identify on'"
                    ),
                })
                .collect::<Vec<_>>()
                .join("\n"))
        }
        Some(x) => Err(format!("unknown command '{x}'")),
    }
}

fn named_cue(name: &str, now: f32) -> Result<Cue, String> {
    // Seed from the trigger time so two blasts in a take differ, but a
    // replayed script is identical.
    let seed = (now * 1000.0) as u32;
    Ok(match name {
        "explosion" => Cue::Explosion { peak: 3.0, duration: 2.5, seed },
        "pulse" => Cue::Pulse { color: Vec3::new(0.3, 0.5, 1.0), hz: 0.5 },
        "alarm" => Cue::Pulse { color: Vec3::new(1.0, 0.05, 0.02), hz: 1.0 },
        "strobe" => Cue::Strobe { color: Vec3::ONE, hz: 8.0, duty: 0.3 },
        "fire" => Cue::Fire { color: Vec3::new(1.0, 0.5, 0.15), seed },
        x => return Err(format!("unknown cue '{x}'")),
    })
}

fn color(words: &[&str]) -> Result<Vec3, String> {
    match words {
        [hex] if hex.starts_with('#') && hex.len() == 7 => {
            let c = |i: usize| {
                u8::from_str_radix(&hex[i..i + 2], 16)
                    .map(|v| v as f32 / 255.0)
                    .map_err(|_| format!("bad colour '{hex}'"))
            };
            Ok(Vec3::new(c(1)?, c(3)?, c(5)?))
        }
        [r, g, b] => {
            let p = |s: &str| s.parse::<f32>().map_err(|_| format!("bad colour '{s}'"));
            Ok(Vec3::new(p(r)?, p(g)?, p(b)?))
        }
        _ => Err("colour is r g b (0..1) or #rrggbb".into()),
    }
}
