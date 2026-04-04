#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
cd "$ROOT_DIR"

LINUX_OUT="$ROOT_DIR/bin/linux-x86_64"
WINDOWS_OUT="$ROOT_DIR/bin/windows-x86_64"
MACOS_OUT="$ROOT_DIR/bin/macos-$(uname -m)"

mkdir -p "$WINDOWS_OUT"

cargo build --release -p arashibrowser

case "$(uname -s)" in
  Linux)
    mkdir -p "$LINUX_OUT"
    cp "target/release/arashibrowser" "$LINUX_OUT/arashibrowser"
    ;;
  Darwin)
    mkdir -p "$MACOS_OUT"
    cp "target/release/arashibrowser" "$MACOS_OUT/arashibrowser"
    ;;
  *)
    echo "Host packaging is only configured for Linux and macOS" >&2
    ;;
esac

if command -v cargo-xwin >/dev/null 2>&1; then
  cargo xwin build --release --target x86_64-pc-windows-msvc -p arashibrowser
  cp "target/x86_64-pc-windows-msvc/release/arashibrowser.exe" "$WINDOWS_OUT/arashibrowser.exe"
else
  echo "cargo-xwin is not installed; skipping Windows packaging" >&2
fi