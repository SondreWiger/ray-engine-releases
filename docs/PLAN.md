# Ray Engine as the primary engine

Status: draft plan, December 2026. Owner: Sondre.

Ray Engine (Rust) replaces INAGE (C#) as the engine Northem builds on. INAGE stays as a
reference prototype: its archetype ECS, its git "LiveSync" and its C# hot reload are the
ideas worth porting. This document covers three things:

1. What "primary" means and the steps to get there.
2. How games will be written in Rust, C# and Python (plus Rhai, which already works).
3. The repository layout now and where it is heading.

## 1. Where 0.2.0 stands

| Area | 0.2.0 today |
| --- | --- |
| App shell | eframe 0.29 + egui_dock, one binary (`ray_engine`) that is both editor and player |
| Editor viewport | CPU ray tracer (`renderer.rs`, rayon), spheres/planes/panel lights, baked lighting |
| GPU | wgpu only in the streamed open-world demo (`world/gpu.rs`) |
| Scripting | Rhai text scripts and node graphs compiled to Rhai (`scripting.rs`, `nodes.rs`) |
| Scenes | JSON (`scene.rs`), projects in `~/Documents/Ray Engine` |
| Team sync | git CLI in `collab.rs`, scene merged with `git merge-file` |
| Shipping | Export to Mac .app/.dmg and Windows .exe from inside the editor; self-updater reads this repo's releases |
| Size | about 10,000 lines of Rust, no tests |

## 2. Steps to "primary"

**P0, done in this change:** the source of the released 0.2.0 is in git with a lockfile,
CI type-checks it on macOS, Linux and Windows, and `packaging/macos/build_dmg.sh`
rebuilds the DMG the same way as the release (binary, Info.plist, source in
`Resources/source`, ad-hoc signature, Applications shortcut). Pushing a `v*` tag builds the
DMG in GitHub Actions and attaches it to a draft release.

**P1, hygiene (small, next):**
- `collab.rs` puts the access token into the remote URL, so git saves it in plain text in
  `team_project/.git/config`. Pass it per command instead (`GIT_ASKPASS` or
  `-c http.extraHeader`), never persisted.
- The menu shows "v0.7" while Cargo says 0.2.0. Use `updater::VERSION` everywhere.
- Upgrade eframe/egui 0.29 to current (0.38 at time of writing) and clear the 34 warnings.
- Add the first tests: scene JSON round trip, physics step determinism, Rhai API smoke test.

**P2, split into crates.** One binary is fine for a prototype; a primary engine needs a lean
player for weak PCs that does not carry the editor. Target crates:

| Crate | Contents |
| --- | --- |
| `ray_core` | math, scene/entity model, physics, story data. No UI, no GPU |
| `ray_render` | wgpu renderer (GPU first, the CPU tracer stays as the reference/bake path) |
| `ray_api` | the one engine API every language binds to (see section 3) |
| `ray_script_*` | language hosts: `rhai`, `python`, `dotnet`, `wasm`, `native` |
| `ray_editor` | egui editor, dock, tools, collab, export |
| `ray_player` | window + `ray_core` + `ray_render` + the hosts a game uses |

Blocker for the split: `export.rs` builds from `CARGO_MANIFEST_DIR/target`, which moves to the
workspace root in a workspace. Switch it to `cargo metadata`'s `target_directory` first.

**P3, renderer on the GPU.** Multi-window output, volumetrics and real-time orbits all need
the wgpu path, not the CPU tracer. That work is planned separately; this layout is what lets
it land as `ray_render` without touching the editor.

## 3. Coding languages in production

### Principle: one API, many hosts

The engine API is written once in Rust (`ray_api`): entities as integer handles, components
read and written in batches, events, time, input, assets, story. It is exposed two ways:

- as Rust traits, for Rust and for the Rhai host, and
- as a stable C ABI (`extern "C"`, versioned), from which C# and Python bindings are generated.

Every language plugs in as a host that implements the same trait:

```rust
pub trait ScriptHost {
    fn load(&mut self, project: &Project) -> Result<()>;
    fn on_start(&mut self, api: &mut Api);
    fn on_update(&mut self, api: &mut Api, dt: f32);
    fn on_event(&mut self, api: &mut Api, ev: &Event);
    fn reload(&mut self, changed: &[PathBuf]) -> Result<()>; // hot reload in the editor
}
```

Rules that keep it fast with many objects: scripts hold handles, never pointers into engine
memory; prefer batch calls (`positions(&ids)`) over one call per object; heavy per-object
work belongs in Rust systems that run in parallel with rayon, and scripts steer them.

### Per language

| | Rhai | Rust | C# | Python |
| --- | --- | --- | --- | --- |
| Role | Zero-setup default, target of node graphs | Engine code and performance systems | Gameplay for most game code | Tools, pipelines, automation, film/stage control |
| How it runs | Embedded interpreter (today) | Compiled into the player; `cdylib` hot reload in the editor; optional WASM (wasmtime) for sandboxed mods | .NET hosted via hostfxr (`netcorehost` crate); hot reload with collectible `AssemblyLoadContext` | Embedded CPython via PyO3 |
| Shipping | In every build | Statically linked, zero overhead | NativeAOT: the game's C# becomes a native library, no .NET install for players | Optional; bundles CPython (about 15 to 30 MB), off by default in players |
| Weak PCs | Fine for light logic | Best | Good with NativeAOT | Avoid per-frame hot paths |
| Needs on dev machine | Nothing | Rust toolchain | .NET 10 SDK | Python 3.12+ |

Cargo features decide what a build contains (`lang-python`, `lang-dotnet`, `lang-wasm`), so
an exported game only carries the hosts its project uses. A project declares them in its
project file, for example `languages = ["rhai", "csharp"]`, and keeps scripts in
`scripts/` by extension (`.rhai`, `.cs`, `.py`, `.rs`).

### Rollout order (recommended)

1. **L1:** carve `ray_api` out of `scripting.rs` and run Rhai on top of it. No user-visible change, but every later host reuses the API.
2. **L2: Python.** Quickest to embed and the best fit for editor tooling and for driving external hardware (screens, cues, lighting) from the Mac.
3. **L3: C#.** The language the original INAGE goal asked for; port INAGE's hot reload design. Generate bindings from the C ABI (for example with `csbindgen`).
4. **L4: Rust hot reload and WASM mods.**

## 4. Repository layout

Now (this branch), kept flat on purpose so the in-editor Windows export keeps working:

```
Cargo.toml, Cargo.lock      the ray_engine crate (unchanged 0.2.0 source)
src/                        engine + editor
update_repo.txt             repo the self-updater reads (SondreWiger/ray-engine-releases)
packaging/macos/            Info.plist, READ ME FIRST.txt, build_dmg.sh
.github/workflows/          ci.yml (check on 3 OSes), release.yml (tag -> DMG -> draft release)
docs/PLAN.md                this plan
```

After P2:

```
crates/ray_core  crates/ray_render  crates/ray_api
crates/ray_script_rhai  crates/ray_script_python  crates/ray_script_dotnet  crates/ray_script_wasm
crates/ray_editor  crates/ray_player
bindings/csharp/Ray.Api      bindings/python/ray
packaging/macos  packaging/windows
samples/   docs/
```

## 5. Open decisions for Sondre

1. **Where the source lives.** This branch puts it in the public `ray-engine-releases` repo,
   next to the releases the updater reads. The 0.2.0 DMG already ships the full source, so
   this exposes nothing new. The alternative is a new private repo for source, with only
   DMGs published here.
2. **Which history is canonical.** The Mac has a local commit (55c8fa5) of the same code
   with no remote. Either push that and drop this branch's import commit, or keep this one.
   This branch is the source bundled in the released DMG; the Mac copy may have newer edits,
   and the lockfile here was regenerated, so compare before choosing.
3. **Language order.** Recommended: Rhai on `ray_api`, then Python, then C#, then Rust hot reload/WASM.
