//! Physical displays: what is plugged in, and a stable name for each one.
//!
//! macOS gives every display a `CGDirectDisplayID`, but that number can change
//! when cables are swapped or the Mac reboots. A rig file must survive that, so
//! we key displays on what the monitor reports about itself over EDID
//! (vendor, model, serial). Cheap monitors often report serial 0, and two
//! identical ones then look the same: those keys get a `#n` suffix from their
//! position in the desktop layout and are flagged `ambiguous`, so the operator
//! confirms them once with the identify pattern.

use serde::{Deserialize, Serialize};

/// Stable key for a physical display, such as `cg:10ac-a0c4-4c4b3132`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct DisplayKey(pub String);

impl std::fmt::Display for DisplayKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DisplayInfo {
    pub key: DisplayKey,
    /// The OS handle for this session only (CGDirectDisplayID on macOS).
    /// winit's `MonitorHandleExtMacOS::native_id()` returns the same number,
    /// which is how the output windows find their monitor.
    pub os_id: u32,
    pub name: String,
    /// Top-left corner in the desktop layout, in points.
    pub origin: [i32; 2],
    /// Size in pixels.
    pub pixels: [u32; 2],
    /// Physical size of the visible area in millimetres, 0 if unknown.
    pub size_mm: [f32; 2],
    pub refresh_hz: f32,
    pub builtin: bool,
    /// True when the EDID data could not tell this display apart from another.
    pub ambiguous: bool,
}

/// Raw facts about one display, before keys are assigned.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RawDisplay {
    pub os_id: u32,
    pub name: String,
    pub vendor: u32,
    pub model: u32,
    pub serial: u32,
    pub origin: [i32; 2],
    pub pixels: [u32; 2],
    pub size_mm: [f32; 2],
    pub refresh_hz: f32,
    pub builtin: bool,
}

/// Something that can list the displays plugged in right now.
pub trait DisplayProvider {
    fn raw_displays(&self) -> Vec<RawDisplay>;

    fn displays(&self) -> Vec<DisplayInfo> {
        assign_keys(self.raw_displays())
    }
}

/// Turns raw EDID facts into stable keys, disambiguating duplicates by layout
/// position (left to right, then top to bottom).
pub fn assign_keys(mut raw: Vec<RawDisplay>) -> Vec<DisplayInfo> {
    raw.sort_by_key(|d| (d.origin[0], d.origin[1], d.os_id));
    let base = |d: &RawDisplay| {
        if d.builtin {
            "builtin".to_string()
        } else {
            format!("cg:{:04x}-{:04x}-{:08x}", d.vendor, d.model, d.serial)
        }
    };
    let mut out = Vec::with_capacity(raw.len());
    for (i, d) in raw.iter().enumerate() {
        let b = base(d);
        let dupes: Vec<usize> = raw
            .iter()
            .enumerate()
            .filter(|(_, o)| base(o) == b)
            .map(|(j, _)| j)
            .collect();
        let ambiguous = dupes.len() > 1 || (!d.builtin && d.serial == 0);
        let key = if dupes.len() > 1 {
            let n = dupes.iter().position(|&j| j == i).unwrap() + 1;
            format!("{b}#{n}")
        } else {
            b
        };
        out.push(DisplayInfo {
            key: DisplayKey(key),
            os_id: d.os_id,
            name: d.name.clone(),
            origin: d.origin,
            pixels: d.pixels,
            size_mm: d.size_mm,
            refresh_hz: d.refresh_hz,
            builtin: d.builtin,
            ambiguous,
        });
    }
    out
}

/// A display list from a file or from code, for working without the hardware.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct FakeDisplays {
    pub displays: Vec<RawDisplay>,
}

impl FakeDisplays {
    /// A MacBook plus `n` identical external monitors in a row to its right,
    /// all reporting serial 0 like cheap panels do.
    pub fn laptop_plus(n: u32) -> Self {
        let mut displays = vec![RawDisplay {
            os_id: 1,
            name: "Built-in Retina Display".into(),
            vendor: 0x610,
            model: 0xa050,
            serial: 0,
            origin: [0, 0],
            pixels: [2940, 1912],
            size_mm: [302.0, 196.0],
            refresh_hz: 60.0,
            builtin: true,
        }];
        for i in 0..n {
            displays.push(RawDisplay {
                os_id: 2 + i,
                name: format!("Generic 24\" ({})", i + 1),
                vendor: 0x10ac,
                model: 0xa0c4,
                serial: 0,
                origin: [1470 + 1920 * i as i32, 0],
                pixels: [1920, 1080],
                size_mm: [527.0, 296.0],
                refresh_hz: 60.0,
                builtin: false,
            });
        }
        Self { displays }
    }
}

impl DisplayProvider for FakeDisplays {
    fn raw_displays(&self) -> Vec<RawDisplay> {
        self.displays.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identical_monitors_get_ordered_suffixes() {
        let d = FakeDisplays::laptop_plus(3).displays();
        let keys: Vec<_> = d.iter().map(|d| d.key.0.as_str()).collect();
        assert_eq!(
            keys,
            [
                "builtin",
                "cg:10ac-a0c4-00000000#1",
                "cg:10ac-a0c4-00000000#2",
                "cg:10ac-a0c4-00000000#3"
            ]
        );
        assert!(!d[0].ambiguous);
        assert!(d[1..].iter().all(|d| d.ambiguous));
    }

    #[test]
    fn serial_numbers_give_unambiguous_keys() {
        let mut f = FakeDisplays::laptop_plus(2);
        f.displays[1].serial = 0x1234;
        f.displays[2].serial = 0x5678;
        let before = f.displays();
        // Swapping cables changes os_id and desktop position, not the key.
        f.displays[1].os_id = 9;
        f.displays[1].origin = [9000, 0];
        let after = f.displays();
        let key_of = |list: &[DisplayInfo], name: &str| {
            list.iter().find(|d| d.name == name).unwrap().key.clone()
        };
        let name = &f.displays[1].name;
        assert_eq!(key_of(&before, name), key_of(&after, name));
        assert_eq!(key_of(&after, name).0, "cg:10ac-a0c4-00001234");
        assert!(after.iter().all(|d| !d.ambiguous));
    }
}
