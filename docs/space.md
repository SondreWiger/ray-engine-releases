# Space: orbits and the ship demo

Open it from the project list (**Demo: Ship in Orbit**), or start straight into it:

```sh
RAY_START=space cargo run --release
RAY_START=space RAY_SPACE_TIME=2400 cargo run --release   # start 40 minutes into the flight
```

## What is in it

| File | What it does |
| --- | --- |
| `src/space/orbit.rs` | Orbital mechanics in f64 and SI units: bodies, gravity, engines, orbital elements, prediction, tests |
| `src/space/app.rs` | The demo: ship attitude, four hull cameras, screens, pop-out windows, controls, orbit map |
| `src/space/gpu.rs` | One WGSL pass per screen: stars, Sun, Moon, Earth (land, ice, clouds, glint, city lights) and a ray-marched atmosphere |

### Physics

- A `System` holds `Body`s. Bodies with `mu > 0` (planets, moons) pull on everything. Ships have `mu = 0`: they
  feel gravity but don't pull back, so many ships cost almost nothing.
- Relations: every body names a `parent`. Elements (apoapsis, periapsis, period, inclination), altitude, the
  orbit frame and the predicted path are all relative to it. Gravity itself is summed over all massive bodies,
  so the Moon really tugs on the ship.
- Engines: thrust (N), Isp (s), dry mass. Propellant burns by the rocket equation and the engine cuts out when
  the tank is empty. Burn directions are prograde, retrograde, normal, anti-normal, radial in and radial out.
- Integrator: kick-drift-kick leapfrog in sub-steps of at most `max_step` (1 s). It keeps orbital energy bounded,
  so time warp up to 1000x stays stable for as long as you run it.
- Ships that hit a surface stop and stay attached to that body.

Tests (`cargo test space::`): a 400 km orbit closes within 50 m after one period, energy drifts less than 1e-6
over 20 orbits, an orbit typed in as elements reads back the same, the autopilot flies a hand-drawn square
around Earth twice within 45 km of the line, an unlimited engine never loses mass, the engine matches the rocket equation and cuts off when dry, a prograde burn raises apoapsis,
a Hohmann transfer lands within 0.1 % of geostationary radius, an orbit around a moving Earth is unchanged,
the Moon's period comes out at 27.4 days, and the predicted path closes.

### Control everything

- **Propellant is unlimited by default** (Engine: untick "unlimited propellant" to get the rocket equation back,
  Refuel to fill up). Max thrust goes from 1 kN to 5 MN.
- **Instant change**: add any velocity (m/s) along prograde, normal or radial with one click; "Circularise here".
- **Map** (M, or the Map / Both tabs): top-down on the orbit plane or from the north. Scroll zooms, right-drag pans.
  - *Draw route*: drag a line around Earth. The ship starts flying it on autopilot right away (orange line,
    ring = next point). Speed 0 means orbital speed; set max acceleration, loop on/off, Stop/Fly, Clear.
    The autopilot cancels gravity, slows down for sharp corners and is cancelled when you burn by hand.
  - *Place ship*: click anywhere outside the atmosphere to put the ship on a circular orbit through that point.
  - Shows the coasting path, apoapsis/periapsis, the Moon and its orbit, a scale bar and the altitude under the cursor.
- **Orbit editor**: type periapsis, apoapsis, inclination, node, periapsis angle and position, or pick ISS, GEO or
  Molniya, then Apply.
- **Ship attitude**: nose along the orbit, at the Moon, at the planet, or hold the current orientation, plus
  yaw/pitch/roll offsets. The cameras turn with the ship.
- **Time**: pause, warp from 0.1x to 100 000x, skip ahead 1 min / 10 min / 1 h / one orbit.
- **Sun, Earth and Moon**: Sun direction and height, Earth spin speed and angle, Moon gravity on/off and Moon distance.
- **Screens**: add (up to 16), rename and remove screens.

### Controls

W/S prograde/retrograde, A/D anti-normal/normal, Q/E radial in/out (hold to burn), `,` and `.` halve or double
time warp, P pauses, M toggles the map. `RAY_SPACE_TAB=map` or `split` starts on the map. The side panel has the same burn buttons, throttle, stats, orbit map and screen settings.

### Screens

The ship flies prograde with its roof away from Earth. Each of the four screens (Front, Right, Back, Left) is
a camera on the hull with its own yaw, pitch and field of view. A screen can instead be:

- **Light**: a solid colour at a set brightness, to light people and props on set.
- **Explosion**: a white flash that decays into flickering orange fire light. "Explode all light screens"
  fires every non-camera screen at once.

Tick **own window** to put a screen in its own native window. Drag that window onto a monitor and tick
**fullscreen** to fill it. Esc or closing the window puts the screen back in the grid.

## Next steps (not done yet)

- Displays by ID: list the Mac's connected displays (CGDirectDisplayID / NSScreen), remember which screen goes on
  which display, and open them there fullscreen automatically.
- Physical calibration: set each camera's FOV and direction from the real monitor size, position and the viewer's
  eye point, so the screens line up as real windows (off-axis projection).
- Control from a second machine or a tablet (cue lights and explosions remotely), and timeline cues for film.
- More bodies (the Sun as a real body, other planets), sphere-of-influence switching for the parent,
  manoeuvre nodes, and a visible ship model for an exterior camera.
