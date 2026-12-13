// Text for the "How it's made" window
use super::Kind;

pub fn files(kind: Kind) -> &'static [(&'static str, &'static str)] {
    match kind {
        Kind::Scene => &[
            ("@scene", "This project's scene.json: every object, light, style and script as data."),
            ("src/scene.rs", "Objects, shapes (sphere, plane, box), materials, behaviors, lights."),
            ("src/editor.rs", "The editor: panels, selection, inspector, Play mode, walking."),
            ("src/scripting.rs", "Rhai runtime: every function scripts can call."),
            ("src/nodes.rs", "Node graph editor. compile() turns nodes into Rhai text."),
            ("src/gameplay.rs", "Player collision with solid objects and the hint/message HUD."),
            ("src/renderer.rs", "CPU ray tracer: one ray per pixel, shadows, reflections, styles."),
            ("src/bvh.rs", "Bounding volume hierarchy that makes ray hits fast."),
            ("src/lighting.rs", "Sun, sky, ambient light, panel lights, day cycle."),
            ("src/style.rs", "Looks: shading modes, outlines, pixel art, fog, presets."),
            ("src/physics.rs", "Rigid bodies (the falling blocks)."),
        ],
        Kind::Farm => &[
            ("src/farm.rs", "The whole game. Start at struct FarmGame, then its update function."),
            ("src/camera.rs", "Isometric and top-down projections, mouse ray (ray_for_pixel)."),
            ("src/renderer.rs", "The farm is drawn by the same ray tracer as the editor."),
            ("src/scene.rs", "The farm builds a Scene of boxes and spheres to render."),
            ("src/style.rs", "Style presets used for the cozy look."),
            ("src/lighting.rs", "Sun and ambient light."),
        ],
        Kind::World => &[
            ("src/world/app.rs", "The screen: input, walking/flying (J), settings panel, stats."),
            ("src/world/streaming.rs", "Quadtree LOD: which tiles exist, background builds, upload budget, cache."),
            ("src/world/terrain.rs", "height(x, z), surface colors, and build_chunk for one tile mesh."),
            ("src/world/noise.rs", "Noise functions that shape mountains and valleys."),
            ("src/world/gpu.rs", "wgpu pipeline and WGSL shaders: terrain, water, sky, fog, tonemap."),
            ("src/world/mod.rs", "Module list for the world."),
        ],
        Kind::Space => &[
            ("src/space/orbit.rs", "Orbital mechanics: bodies, gravity, engines, orbital elements, the integrator and its tests."),
            ("src/space/app.rs", "The demo: ship attitude, four cameras, screens (camera, light, explosion), pop-out windows, controls."),
            ("src/space/gpu.rs", "WGSL shader: stars, Sun, Moon, Earth surface and clouds, and the ray-marched atmosphere."),
        ],
    }
}

pub fn intro(kind: Kind) -> &'static str {
    match kind {
        Kind::Scene => "How the Editor Showcase is built

Everything you see is data in this project's scene.json. The editor loads it, you change it, Save writes it back.
- Objects: each has a shape (sphere, plane, box), a material (color, reflectivity, checker, glow) and an optional behavior (bob, orbit). Names starting with ~ are not solid.
- Lights: point lights in scene.lights, plus sun, sky, ambient and panel lights in scene.env.
- Style: scene.style picks the look (shading, outlines, pixel size, fog).
- Scripts: scene.scripts holds Rhai text scripts and node graphs. Node graphs compile to Rhai.

Every frame in Play mode:
1. scripting.rs runs on_update(dt), and on_interact(name) when you press E while looking at an object.
2. gameplay.rs pushes you out of solid objects and draws the hint and message text.
3. renderer.rs ray traces the picture: bvh.rs finds what each ray hits, shadow rays test the lights, mirrors bounce, then style.rs applies the look.

Try it: open Code, press + Example, then press Play.",

        Kind::Farm => "How Cozy Farm is built

The whole game is Rust code in src/farm.rs, not a scene file. To change it you edit the code and run cargo run --release again.
- Tiles: the farm is a grid of tiles (grass, soil, locked land you can buy).
- Crops: a planted tile holds a Crop with a type and a growth timer. Timers advance every frame. Click a ripe crop to harvest it for coins, then plant a new seed.
- Shop: coins buy seeds and more land, which grows the grid.
- Characters: the player character types and their looks are defined in farm.rs.
- Drawing: each frame the farm builds a Scene and draws it with the same ray tracer as the editor, through an isometric camera (camera.rs) and a style preset (style.rs).
- Clicking: the mouse position becomes a ray (ray_for_pixel), and where it hits the ground tells which tile you clicked.

Good first edits: search farm.rs for grow times and prices and change the numbers.",

        Kind::World => "How the Open World is built

Nothing is stored on disk. The terrain is calculated from math (noise) as you move, so the world never ends.
- terrain.rs: height(x, z) stacks layers of noise (noise.rs) into mountains, hills and valleys. build_chunk makes one tile mesh, colors it by height and slope, and adds skirts that hide cracks between detail levels.
- streaming.rs: a quadtree around the camera. Close tiles are small and detailed, far tiles are big and simple (64 m chunks, up to 9 levels). Tiles are built on background threads, uploaded a few per frame, and old ones are dropped when the cache is full.
- gpu.rs: wgpu with WGSL shaders. Positions are relative to the camera so precision stays good far from the start. Reversed-Z depth means no far clipping plane. HDR rendering with ACES tonemapping, water, sky and fog.
- app.rs: input, walking with gravity (J toggles flying), the settings panel (view distance, detail) and the stats.

Good first edits: change the noise in height() for new landscapes, or the colors in surface_color().",

        Kind::Space => "How Ship in Orbit is built

The physics and the picture are separate. orbit.rs simulates; gpu.rs draws what four cameras on the ship see.
- orbit.rs: a System of Bodies in metres and seconds (f64). Planets have mu (G times mass) and pull on everything; ships have mu 0, an Engine (thrust, Isp) and propellant. step(dt) runs a leapfrog integrator in sub-steps, so time warp keeps orbits stable. elements() gives apoapsis, periapsis, period and inclination relative to the parent body.
- app.rs: the ship points prograde with its roof away from Earth. Each screen has a camera direction (yaw/pitch/FOV) on the hull, or acts as a light panel or explosion flash. Tick own window to put a screen in a separate window you can drag onto a monitor and make fullscreen.
- gpu.rs: no meshes. Each pixel casts a ray: Earth (continents, clouds, city lights, ocean glint), Moon, stars and Sun, then the atmosphere is ray-marched as a volume for the blue limb and sunsets.

Good first edits: change the orbit in System::earth_moon_ship, or the engine's thrust and Isp.",
    }
}
