# ray_stage

Drive several physical screens from Ray Engine: identify each one, place it on
a measured rig around the viewer, and give it a role.

| Role | What the screen shows |
|---|---|
| `Window` | The world as seen through a hole in the wall where the screen is, from the viewer's eye (off-axis projection). Neighbouring screens line up. |
| `Camera { fov_deg }` | A fixed lens pointing the way the screen faces. |
| `Light { color }` | A flat colour: the screen is a light panel. |
| `WorldLight` | The average colour of the window view: the planet's glow or the sun, thrown onto the actors. |
| `Cue { cue, start }` | A light cue such as an explosion flash, a pulse, an alarm, a strobe or firelight. |
| `Off` | Black. |

This is a prototype. It has no window or GPU code: it decides what every
display must show, and the engine draws it. It runs on a fake display list, so
it was built and tested without the Mac or the screens.

## Try it

```sh
cargo test
cargo run --release --example fake_rig -- preview.ppm
```

`fake_rig` builds the ship mock-up (four 24" windows round the pilot and two
ceiling light panels), on a fake MacBook with six identical monitors. It
draws the four windows from a ship in a 400 km orbit, the identify pattern,
and an explosion cue fired from the port side that reaches the far screens a
moment later.

## How the pieces fit

```
DisplayProvider ──► Vec<DisplayInfo>          what is plugged in (macos.rs or FakeDisplays)
Rig (JSON file)  ──► screens + placement + role, bound to display keys
Stage::frame(t, ship_pose) ──► Vec<DisplayFrame>   one per display:
        Render { view } | AverageOf { view } | Fill { color } | Identify { number }
Stage::command("cue all explosion from port") ──► operator control
```

* **Display identity.** macOS display IDs change when cables move, so the rig
  binds to a key made from what the monitor reports (vendor, model, serial):
  `cg:10ac-a0c4-4c4b3132`. Monitors that report no serial get `#1`, `#2`… by
  desk position and are flagged ambiguous; `identify on` puts a big number
  on every screen so the operator can check and `bind port 3`.
* **Window maths.** `rig::window_view` is Kooima's generalised perspective
  projection. Matrices are wgpu-style (right-handed, depth 0..1).
* **Big worlds.** The ship pose is f64 and views are eye-relative: render
  `(p_world - view.eye).as_vec3()`. At orbital distances f32 positions are
  only good to about a metre, so absolute f32 coordinates would shake.
* **Cues** are pure functions of time, so takes repeat exactly and a cue can
  follow film timecode.

## Wiring it into Ray Engine (next step, needs the source)

1. On start and on display change, `ray_stage::system_displays()`.
2. One borderless fullscreen winit window per bound display, found by
   `MonitorHandleExtMacOS::native_id() == DisplayInfo::os_id`, each with its
   own wgpu surface on one shared device. Keep these out of the egui editor
   windows so the editor's repaint does not hold them back.
3. Each frame: `stage.frame(t, ship_pose)`; render `Render` views with the
   scene renderer, render `AverageOf` at 32x18 and fill with the mean, clear
   to the colour for `Fill`, draw the number for `Identify`.
4. A console panel in the editor that sends lines to `Stage::command`, and
   later an OSC or TCP listener so a lighting desk or a phone can fire cues.

## What needs the real Mac and screens

* `macos.rs` (CoreGraphics) compiles for `aarch64-apple-darwin` but has not
  run. Check the vendor, model and serial each monitor reports.
* How many external displays the Mac drives. An M4 MacBook Air drives two
  external displays natively; more need DisplayLink adapters (USB, CPU
  encoded, adds latency) or a Mac with more display outputs.
* Frame sync across screens: all windows should present the same frame.
  Measure tearing and lag with a moving object crossing a seam.
* Real brightness of a screen used as a light, and whether DDC/CI backlight
  control (for example `m1ddc`) works on these monitors.
* Measure the built mock-up and put the numbers in the rig file: screen
  centres, sizes of the picture area (not the bezel), and the eye point.
