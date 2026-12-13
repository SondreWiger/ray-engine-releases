//! # ray_stage
//!
//! Drive physical screens from Ray Engine. Each screen connected to the Mac
//! is identified, placed on a measured rig around a viewer, and given a
//! role: a window into the world, a fixed camera, a light, the world's light,
//! or a light cue such as an explosion flash for film.
//!
//! The crate has no windowing or GPU code. It decides what each display
//! shows; the engine's renderer draws it. See README.md for how it plugs in.

pub mod command;
pub mod cue;
pub mod display;
pub mod rig;
pub mod stage;

#[cfg(target_os = "macos")]
pub mod macos;

pub use cue::Cue;
pub use display::{DisplayInfo, DisplayKey, DisplayProvider, FakeDisplays};
pub use rig::{ScreenPlacement, ScreenView, SetPose};
pub use stage::{DisplayFrame, Output, Rig, Role, Screen, Stage};

/// The display list of this machine: CoreGraphics on macOS, empty elsewhere.
pub fn system_displays() -> Vec<DisplayInfo> {
    #[cfg(target_os = "macos")]
    {
        macos::MacDisplays.displays()
    }
    #[cfg(not(target_os = "macos"))]
    {
        Vec::new()
    }
}

impl Rig {
    /// The ship mock-up: four 24" screens 0.9 m from the pilot's head, one
    /// on each side (forward, port, aft, starboard), and two more overhead
    /// facing down as light panels.
    pub fn ship_demo() -> Self {
        let size = [0.527, 0.296];
        let window = |name: &str, yaw: f32| Screen {
            name: name.into(),
            display: None,
            placement: ScreenPlacement::around(0.9, yaw, 0.0, size),
            role: Role::Window,
        };
        let light = |name: &str, yaw: f32| Screen {
            name: name.into(),
            display: None,
            placement: ScreenPlacement::around(0.7, yaw, 70.0, size),
            role: Role::WorldLight,
        };
        Rig {
            eye: glam::Vec3::ZERO,
            near: 0.05,
            far: 1.0e9,
            screens: vec![
                window("forward", 0.0),
                window("port", 90.0),
                window("aft", 180.0),
                window("starboard", -90.0),
                light("ceiling_fwd", 0.0),
                light("ceiling_aft", 180.0),
            ],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Vec3;

    fn demo() -> Stage {
        let mut s = Stage::new(Rig::ship_demo(), FakeDisplays::laptop_plus(6).displays());
        for (i, name) in ["forward", "port", "aft", "starboard", "ceiling_fwd", "ceiling_aft"]
            .iter()
            .enumerate()
        {
            s.command(&format!("bind {name} {}", i + 2), 0.0).unwrap();
        }
        s
    }

    #[test]
    fn identify_then_bind_by_number() {
        let mut s = Stage::new(Rig::ship_demo(), FakeDisplays::laptop_plus(2).displays());
        s.command("identify on", 0.0).unwrap();
        let f = s.frame(0.0, SetPose::IDENTITY);
        assert!(matches!(f[2].output, Output::Identify { number: 3, .. }));
        s.command("bind port 3", 0.0).unwrap();
        s.command("identify off", 0.0).unwrap();
        let f = s.frame(0.0, SetPose::IDENTITY);
        assert_eq!(f[2].screen.as_deref(), Some("port"));
        assert!(matches!(f[2].output, Output::Render { .. }));
        // Laptop screen is not on the rig: black.
        assert_eq!(f[0].output, Output::Fill { color: Vec3::ZERO });
    }

    #[test]
    fn status_reports_unbound_missing_and_ambiguous() {
        let mut s = demo();
        assert!(s.command("status", 0.0).unwrap().contains("no serial number"));
        s.set_displays(FakeDisplays::laptop_plus(3).displays());
        let st = s.command("status", 0.0).unwrap();
        assert!(st.contains("aft: display") && st.contains("not connected"), "{st}");
    }

    #[test]
    fn rebinding_a_display_frees_the_old_screen() {
        let mut s = demo();
        s.command("bind aft 2", 0.0).unwrap();
        assert!(s.rig.screens.iter().find(|x| x.name == "forward").unwrap().display.is_none());
    }

    #[test]
    fn explosion_from_port_reaches_starboard_later() {
        let mut s = demo();
        s.command("cue all explosion from port stagger 0.2", 10.0).unwrap();
        let start = |n: &str| match &s.rig.screens.iter().find(|x| x.name == n).unwrap().role {
            Role::Cue { start, .. } => *start,
            r => panic!("{r:?}"),
        };
        assert_eq!(start("port"), 10.0);
        assert!((start("starboard") - (10.0 + 1.8 * 0.2)).abs() < 1e-4);
        let f = s.frame(10.1, SetPose::IDENTITY);
        let lum = |name: &str| match &f.iter().find(|d| d.screen.as_deref() == Some(name)).unwrap().output {
            Output::Fill { color } => color.max_element(),
            o => panic!("{o:?}"),
        };
        assert!(lum("port") > 1.0 && lum("starboard") == 0.0);
    }

    #[test]
    fn light_and_errors() {
        let mut s = demo();
        s.command("light ceiling_fwd #ff8000", 0.0).unwrap();
        let f = s.frame(0.0, SetPose::IDENTITY);
        assert_eq!(f[5].output, Output::Fill { color: Vec3::new(1.0, 128.0 / 255.0, 0.0) });
        assert!(s.command("light nowhere 1 1 1", 0.0).is_err());
        assert!(s.command("bind port 99", 0.0).is_err());
        assert!(s.command("dance", 0.0).is_err());
    }

    #[test]
    fn rig_file_round_trips() {
        let s = demo();
        let json = serde_json::to_string_pretty(&s.rig).unwrap();
        let back: Rig = serde_json::from_str(&json).unwrap();
        assert_eq!(back, s.rig);
    }

    #[test]
    fn neighbouring_windows_meet_at_the_same_direction() {
        // A far object slightly left of ahead shows on the forward window
        // and not on the port one, as through real windows.
        let s = demo();
        let f = s.frame(0.0, SetPose::IDENTITY);
        let view = |name: &str| match &f.iter().find(|d| d.screen.as_deref() == Some(name)).unwrap().output {
            Output::Render { view } => *view,
            o => panic!("{o:?}"),
        };
        let fwd = view("forward");
        let p = (Vec3::new(-0.2, 0.1, -1.0).normalize() * 1.0e6).as_dvec3();
        let ndc = fwd.project(p);
        assert!(ndc.x.abs() < 1.0 && ndc.y.abs() < 1.0);
        let port = view("port");
        let ndc = port.project(p);
        assert!(ndc.x.abs() > 1.0, "should be off the port screen");
    }
}
