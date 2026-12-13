# Ray Engine

A Rust game engine and editor: scenes, physics, lighting, Rhai scripts and node graphs,
story tools, team sync over git, and export to Mac and Windows.

**Just want to use it?** Download the newest DMG from [Releases](https://github.com/SondreWiger/ray-engine-releases/releases).

## Build from source

```sh
cargo run --release                 # run the editor
packaging/macos/build_dmg.sh        # on a Mac: build dist/Ray-Engine-<version>.dmg
```

Needs the Rust toolchain (stable). Releasing: bump `version` in `Cargo.toml`, push a tag
`v<version>`; GitHub Actions builds the DMG and attaches it to a draft release. Publish the
draft and the in-app updater offers it to everyone.

## Roadmap

See [docs/PLAN.md](docs/PLAN.md): making Ray Engine the primary Northem engine, and how
games will be written in Rust, C# and Python.
