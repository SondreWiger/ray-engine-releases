# Ray Engine

A Rust game engine and editor: scenes, physics, lighting, Rhai scripts and node graphs,
story tools, team sync over git, and export to Mac and Windows.

**Just want to use it?** Download the newest DMG from [Releases](https://github.com/SondreWiger/ray-engine-releases/releases).

## Build from source

```sh
cargo run --release                 # run the editor
packaging/macos/build_dmg.sh        # on a Mac: build dist/Ray-Engine-<version>.dmg
```

Needs the Rust toolchain (stable). Releasing: bump `version` in `Cargo.toml`, run
`packaging/macos/build_dmg.sh` on the Mac, then create a GitHub release tagged `v<version>`
and attach the DMG from `dist/`. The in-app updater offers the newest release's DMG to everyone.

## Roadmap

See [docs/PLAN.md](docs/PLAN.md): making Ray Engine the primary Northem engine, and how
games will be written in Rust, C# and Python.
