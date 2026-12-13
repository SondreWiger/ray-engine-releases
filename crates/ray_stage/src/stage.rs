//! The stage: binds rig screens to physical displays, gives each one a role,
//! and works out what every display must show this frame.
//!
//! The renderer never decides anything here. Each frame it asks
//! [`Stage::frame`] for a list of [`Output`]s, one per connected display, and
//! draws them: a camera view, a flat colour, or the identify pattern.

use crate::cue::{Cue, Rgb};
use crate::display::{DisplayInfo, DisplayKey};
use crate::rig::{fixed_view, window_view, ScreenPlacement, ScreenView, SetPose};
use glam::Vec3;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    /// A window into the world from the viewer's eye (off-axis camera).
    Window,
    /// A fixed lens looking the way the screen faces.
    Camera { fov_deg: f32 },
    /// A flat light of one colour.
    Light { color: Rgb },
    /// The light the world would throw through this window: the engine
    /// renders the window view small and shows its average colour. Puts
    /// sunlight or a planet's glow on the actors' faces.
    WorldLight,
    /// Plays a light cue started at `start` (stage seconds).
    Cue { cue: Cue, start: f32 },
    Off,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Screen {
    pub name: String,
    /// Which physical display shows this screen. `None` until bound.
    #[serde(default)]
    pub display: Option<DisplayKey>,
    pub placement: ScreenPlacement,
    pub role: Role,
}

/// The rig file: a set of screens around one viewer.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Rig {
    /// Viewer's eye, or the film camera's lens, in set space (metres).
    /// Update it every frame from head or camera tracking if you have it.
    pub eye: Vec3,
    #[serde(default = "default_near")]
    pub near: f32,
    #[serde(default = "default_far")]
    pub far: f32,
    pub screens: Vec<Screen>,
}

fn default_near() -> f32 {
    0.05
}
fn default_far() -> f32 {
    1.0e9
}

/// What one physical display shows this frame.
#[derive(Debug, Clone, PartialEq)]
pub enum Output {
    /// Render the world with this camera, full screen.
    Render { view: ScreenView },
    /// Render the world small with this camera, then fill the screen with
    /// the average colour of that image.
    AverageOf { view: ScreenView },
    /// Fill the screen with a colour (linear RGB, may exceed 1).
    Fill { color: Rgb },
    /// Big number and a colour, so a person can tell the screens apart.
    Identify { number: usize, color: Rgb },
}

#[derive(Debug, Clone, PartialEq)]
pub struct DisplayFrame {
    pub display: DisplayKey,
    pub os_id: u32,
    pub pixels: [u32; 2],
    /// Rig screen shown here, if this display is bound.
    pub screen: Option<String>,
    pub output: Output,
}

/// Problems that stop the rig from matching the hardware.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RigIssue {
    /// A screen's display is not connected.
    Missing { screen: String, display: DisplayKey },
    /// A screen has no display bound yet.
    Unbound { screen: String },
    /// Bound to a display whose key could swap with an identical one.
    Ambiguous { screen: String, display: DisplayKey },
}

pub struct Stage {
    pub rig: Rig,
    pub displays: Vec<DisplayInfo>,
    pub identify: bool,
}

/// Clearly different colours for identify numbers.
pub fn identify_color(number: usize) -> Rgb {
    const C: [[f32; 3]; 8] = [
        [0.9, 0.2, 0.2],
        [0.2, 0.7, 0.25],
        [0.2, 0.4, 0.95],
        [0.95, 0.8, 0.1],
        [0.8, 0.25, 0.85],
        [0.1, 0.8, 0.85],
        [1.0, 0.55, 0.1],
        [0.85, 0.85, 0.85],
    ];
    Vec3::from(C[(number.max(1) - 1) % C.len()])
}

impl Stage {
    pub fn new(rig: Rig, displays: Vec<DisplayInfo>) -> Self {
        Self { rig, displays, identify: false }
    }

    /// Replace the display list, for example after a monitor was plugged in.
    pub fn set_displays(&mut self, displays: Vec<DisplayInfo>) {
        self.displays = displays;
    }

    fn display(&self, key: &DisplayKey) -> Option<&DisplayInfo> {
        self.displays.iter().find(|d| &d.key == key)
    }

    pub fn screen_mut(&mut self, name: &str) -> Option<&mut Screen> {
        self.rig.screens.iter_mut().find(|s| s.name == name)
    }

    pub fn issues(&self) -> Vec<RigIssue> {
        self.rig
            .screens
            .iter()
            .filter_map(|s| match &s.display {
                None => Some(RigIssue::Unbound { screen: s.name.clone() }),
                Some(k) => match self.display(k) {
                    None => Some(RigIssue::Missing { screen: s.name.clone(), display: k.clone() }),
                    Some(d) if d.ambiguous => {
                        Some(RigIssue::Ambiguous { screen: s.name.clone(), display: k.clone() })
                    }
                    Some(_) => None,
                },
            })
            .collect()
    }

    /// Start a cue on several screens. With `origin`, screens further from
    /// that point start later by `seconds_per_metre`, so a blast on the port
    /// side reaches the starboard screens a moment after.
    pub fn trigger_cue(
        &mut self,
        screens: &[String],
        cue: Cue,
        now: f32,
        origin: Option<Vec3>,
        seconds_per_metre: f32,
    ) {
        for s in self.rig.screens.iter_mut().filter(|s| screens.contains(&s.name)) {
            let delay = origin
                .map(|o| o.distance(s.placement.center) * seconds_per_metre)
                .unwrap_or(0.0);
            s.role = Role::Cue { cue: cue.clone(), start: now + delay };
        }
    }

    /// Everything each connected display must show at stage time `t`, with
    /// the set placed in the world by `set` (the ship's pose).
    pub fn frame(&self, t: f32, set: SetPose) -> Vec<DisplayFrame> {
        let rig = &self.rig;
        self.displays
            .iter()
            .enumerate()
            .map(|(i, d)| {
                let screen = rig
                    .screens
                    .iter()
                    .find(|s| s.display.as_ref() == Some(&d.key));
                let output = if self.identify {
                    Output::Identify { number: i + 1, color: identify_color(i + 1) }
                } else if let Some(s) = screen {
                    let window =
                        || window_view(&s.placement, rig.eye, set, rig.near, rig.far);
                    match &s.role {
                        Role::Window => Output::Render { view: window() },
                        Role::Camera { fov_deg } => Output::Render {
                            view: fixed_view(&s.placement, *fov_deg, set, rig.near, rig.far),
                        },
                        Role::WorldLight => Output::AverageOf { view: window() },
                        Role::Light { color } => Output::Fill { color: *color },
                        Role::Cue { cue, start } => Output::Fill { color: cue.sample(t - start) },
                        Role::Off => Output::Fill { color: Vec3::ZERO },
                    }
                } else {
                    Output::Fill { color: Vec3::ZERO }
                };
                DisplayFrame {
                    display: d.key.clone(),
                    os_id: d.os_id,
                    pixels: d.pixels,
                    screen: screen.map(|s| s.name.clone()),
                    output,
                }
            })
            .collect()
    }

    /// Run one operator command; returns a line to show the operator.
    /// See [`crate::command`] for the language.
    pub fn command(&mut self, line: &str, now: f32) -> Result<String, String> {
        crate::command::run(self, line, now)
    }

    /// Screens that a command target names: one screen, or `all`.
    pub(crate) fn targets(&self, who: &str) -> Result<Vec<String>, String> {
        if who == "all" {
            Ok(self.rig.screens.iter().map(|s| s.name.clone()).collect())
        } else if self.rig.screens.iter().any(|s| s.name == who) {
            Ok(vec![who.to_string()])
        } else {
            Err(format!("no screen called '{who}'"))
        }
    }

    /// Display by identify number (1-based, as shown on screen) or by key.
    pub(crate) fn display_by_ref(&self, r: &str) -> Result<DisplayKey, String> {
        if let Ok(n) = r.trim_start_matches('#').parse::<usize>() {
            return self
                .displays
                .get(n.wrapping_sub(1))
                .map(|d| d.key.clone())
                .ok_or_else(|| format!("no display number {n}"));
        }
        self.displays
            .iter()
            .find(|d| d.key.0 == r)
            .map(|d| d.key.clone())
            .ok_or_else(|| format!("no display '{r}'"))
    }
}
