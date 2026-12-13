//! Real display list on macOS, read through CoreGraphics.
//!
//! Written against the CoreGraphics C API so the crate needs no extra
//! dependencies. Not yet run on hardware: see the crate README.

use crate::display::{DisplayProvider, RawDisplay};
use std::ffi::c_void;

#[repr(C)]
#[derive(Clone, Copy)]
struct CGPoint {
    x: f64,
    y: f64,
}
#[repr(C)]
#[derive(Clone, Copy)]
struct CGSize {
    width: f64,
    height: f64,
}
#[repr(C)]
#[derive(Clone, Copy)]
struct CGRect {
    origin: CGPoint,
    size: CGSize,
}

type CGDirectDisplayID = u32;
type CGDisplayModeRef = *mut c_void;

#[link(name = "CoreGraphics", kind = "framework")]
extern "C" {
    fn CGGetActiveDisplayList(max: u32, ids: *mut CGDirectDisplayID, count: *mut u32) -> i32;
    fn CGDisplayVendorNumber(d: CGDirectDisplayID) -> u32;
    fn CGDisplayModelNumber(d: CGDirectDisplayID) -> u32;
    fn CGDisplaySerialNumber(d: CGDirectDisplayID) -> u32;
    fn CGDisplayIsBuiltin(d: CGDirectDisplayID) -> u32;
    fn CGDisplayBounds(d: CGDirectDisplayID) -> CGRect;
    fn CGDisplayPixelsWide(d: CGDirectDisplayID) -> usize;
    fn CGDisplayPixelsHigh(d: CGDirectDisplayID) -> usize;
    fn CGDisplayScreenSize(d: CGDirectDisplayID) -> CGSize;
    fn CGDisplayCopyDisplayMode(d: CGDirectDisplayID) -> CGDisplayModeRef;
    fn CGDisplayModeGetRefreshRate(m: CGDisplayModeRef) -> f64;
    fn CGDisplayModeGetPixelWidth(m: CGDisplayModeRef) -> usize;
    fn CGDisplayModeGetPixelHeight(m: CGDisplayModeRef) -> usize;
    fn CGDisplayModeRelease(m: CGDisplayModeRef);
}

/// Lists the displays macOS has active right now.
#[derive(Debug, Default, Clone, Copy)]
pub struct MacDisplays;

impl DisplayProvider for MacDisplays {
    fn raw_displays(&self) -> Vec<RawDisplay> {
        let mut ids = [0u32; 32];
        let mut count = 0u32;
        // SAFETY: the buffer holds 32 ids and we pass that as the maximum.
        let err = unsafe { CGGetActiveDisplayList(32, ids.as_mut_ptr(), &mut count) };
        if err != 0 {
            return Vec::new();
        }
        ids[..count as usize]
            .iter()
            .map(|&id| unsafe {
                // SAFETY: id came from CGGetActiveDisplayList; the mode is
                // released after use and null-checked first.
                let bounds = CGDisplayBounds(id);
                let mm = CGDisplayScreenSize(id);
                let mode = CGDisplayCopyDisplayMode(id);
                let (hz, pw, ph) = if mode.is_null() {
                    (0.0, CGDisplayPixelsWide(id), CGDisplayPixelsHigh(id))
                } else {
                    let r = (
                        CGDisplayModeGetRefreshRate(mode),
                        CGDisplayModeGetPixelWidth(mode),
                        CGDisplayModeGetPixelHeight(mode),
                    );
                    CGDisplayModeRelease(mode);
                    r
                };
                let builtin = CGDisplayIsBuiltin(id) != 0;
                RawDisplay {
                    os_id: id,
                    name: if builtin {
                        "Built-in display".into()
                    } else {
                        format!("Display {id}")
                    },
                    vendor: CGDisplayVendorNumber(id),
                    model: CGDisplayModelNumber(id),
                    serial: CGDisplaySerialNumber(id),
                    origin: [bounds.origin.x as i32, bounds.origin.y as i32],
                    pixels: [pw as u32, ph as u32],
                    size_mm: [mm.width as f32, mm.height as f32],
                    // Many external panels report 0 here; treat as 60.
                    refresh_hz: if hz > 0.0 { hz as f32 } else { 60.0 },
                    builtin,
                }
            })
            .collect()
    }
}
