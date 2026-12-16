#!/usr/bin/env bash
# Cadangan: rakit paket Windows dari Linux (cross-compile). Jalur utama adalah GitHub Actions.
# Butuh: rustup target x86_64-pc-windows-gnu, mingw-w64, makensis, zip.
# Pakai: scripts/build-release.sh v0.1.0 <folder berisi jolteon.exe bonedry.exe sculta.exe>
set -euo pipefail
TAG=${1:?tag}; EXT=${2:?folder exe 3D}
ROOT=$(cd "$(dirname "$0")/.." && pwd)
cd "$ROOT"
cargo build --release --target x86_64-pc-windows-gnu
D="$ROOT/dist/oputmaze"
rm -rf "$ROOT/dist"; mkdir -p "$D/bin"
cp target/x86_64-pc-windows-gnu/release/oputmaze.exe "$D/"
cp -r worker plugin tools examples scripts "$D/"
cp LICENSE README.md THIRD_PARTY.md "$D/"
find "$D" -name __pycache__ -prune -exec rm -rf {} +
find "$D/examples" \( -name .oputmaze -o -name export \) -prune -exec rm -rf {} +
cp "$EXT"/jolteon.exe "$EXT"/bonedry.exe "$EXT"/sculta.exe "$D/bin/"
(cd "$ROOT/dist" && zip -qr "oputmaze-$TAG-windows-x64.zip" oputmaze)
(cd "$ROOT/installer" && makensis -V2 -DVERSION="${TAG#v}" -DSRC="$D" -DOUT="$ROOT/dist/oputmaze-$TAG-windows-x64-setup.exe" oputmaze.nsi)
ls -la "$ROOT/dist"
