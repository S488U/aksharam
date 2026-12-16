#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "$ROOT_DIR"

BIN_PATH="${1:-target/release/aksharam}"
if [[ ! -x "$BIN_PATH" ]]; then
  echo "Building release binary..."
  cargo build --release --locked
  BIN_PATH="target/release/aksharam"
fi

ABS_BIN="$(readlink -f "$BIN_PATH")"
DATA_HOME="${XDG_DATA_HOME:-$HOME/.local/share}"
BIN_HOME="${HOME}/.local/bin"

mkdir -p "$BIN_HOME" "${DATA_HOME}/applications" "${DATA_HOME}/metainfo"
ln -sf "$ABS_BIN" "${BIN_HOME}/aksharam"

for size in 16 32 48 64 128 256 512; do
  mkdir -p "${DATA_HOME}/icons/hicolor/${size}x${size}/apps"
  install -m644 \
    "assets/icons/hicolor/${size}x${size}/apps/aksharam.png" \
    "${DATA_HOME}/icons/hicolor/${size}x${size}/apps/aksharam.png"
done

sed "s|^Exec=.*|Exec=${ABS_BIN} %F|" \
  "packaging/linux/io.github.s488u.aksharam.desktop" \
  > "${DATA_HOME}/applications/io.github.s488u.aksharam.desktop"
chmod 644 "${DATA_HOME}/applications/io.github.s488u.aksharam.desktop"

install -m644 \
  "packaging/linux/io.github.s488u.aksharam.metainfo.xml" \
  "${DATA_HOME}/metainfo/io.github.s488u.aksharam.metainfo.xml"

if command -v update-desktop-database >/dev/null 2>&1; then
  update-desktop-database "${DATA_HOME}/applications" || true
fi
if command -v gtk-update-icon-cache >/dev/null 2>&1; then
  gtk-update-icon-cache -f -t "${DATA_HOME}/icons/hicolor" || true
fi
if command -v kbuildsycoca6 >/dev/null 2>&1; then
  kbuildsycoca6 >/dev/null 2>&1 || true
fi

echo "Installed desktop entry and icons for io.github.s488u.aksharam into ${DATA_HOME}"
