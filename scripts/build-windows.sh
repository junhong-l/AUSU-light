#!/usr/bin/env bash
# Cross-build the Windows x64 installer from Linux (cargo-xwin + NSIS).
set -euo pipefail

cd "$(dirname "$0")/.."

export PATH="${HOME}/.cargo/bin:${PATH}"
export XWIN_CACHE_DIR="${XWIN_CACHE_DIR:-${HOME}/.cache/xwin}"

VERSION=$(node -p "require('./package.json').version")

npx tauri build \
  --runner cargo-xwin \
  --target x86_64-pc-windows-msvc \
  --bundles nsis

TARGET_DIR="src-tauri/target/x86_64-pc-windows-msvc/release"
mkdir -p release
cp "${TARGET_DIR}/asus-light.exe" "release/ASUS Light.exe"
cp "${TARGET_DIR}/bundle/nsis/ASUS Light_${VERSION}_x64-setup.exe" release/

cd release
sha256sum "ASUS Light.exe" "ASUS Light_${VERSION}_x64-setup.exe" > SHA256SUMS.txt
cat SHA256SUMS.txt
