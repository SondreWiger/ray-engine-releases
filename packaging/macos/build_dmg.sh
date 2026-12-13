#!/usr/bin/env bash
# Build "Ray Engine.app" and Ray-Engine-<version>.dmg the same way as the 0.2.0 release:
# release binary + Info.plist + the engine source in Resources/source (read by the in-app guide),
# ad-hoc signed, packed into a compressed DMG with an Applications shortcut.
# Run on a Mac from the repo root:  packaging/macos/build_dmg.sh
set -euo pipefail
cd "$(dirname "$0")/../.."
ROOT="$PWD"
VERSION="$(sed -n 's/^version *= *"\(.*\)"/\1/p' Cargo.toml | head -1)"
TARGET="${TARGET:-}"            # e.g. aarch64-apple-darwin or x86_64-apple-darwin; empty = host

if [ -n "$TARGET" ]; then
  cargo build --release --locked --target "$TARGET"
  BIN="target/$TARGET/release/ray_engine"
  SUFFIX="-$TARGET"
else
  cargo build --release --locked
  BIN="target/release/ray_engine"
  SUFFIX=""
fi

STAGE="dist/stage"
APP="$STAGE/Ray Engine.app"
rm -rf "$STAGE" && mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources/source"
cp "$BIN" "$APP/Contents/MacOS/ray_engine"
sed "s/0\.2\.0/$VERSION/g" packaging/macos/Info.plist > "$APP/Contents/Info.plist"
cp -R Cargo.toml Cargo.lock update_repo.txt src "$APP/Contents/Resources/source/"
cp "packaging/macos/READ ME FIRST.txt" "$STAGE/"
ln -s /Applications "$STAGE/Applications"
codesign --force --deep -s - "$APP" || echo "warning: ad-hoc signing failed"

DMG="dist/Ray-Engine-$VERSION$SUFFIX.dmg"
rm -f "$DMG"
hdiutil create -volname "Ray Engine" -srcfolder "$STAGE" -ov -format UDZO "$DMG"
echo "Built $ROOT/$DMG"
