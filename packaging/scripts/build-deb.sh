#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "$ROOT_DIR"

BIN_PATH="${1:-target/release/aksharam}"
if [[ ! -x "$BIN_PATH" ]]; then
  echo "Release binary not found at $BIN_PATH; building..."
  cargo build --release --locked
  BIN_PATH="target/release/aksharam"
fi

VERSION="$(grep -m1 '^version = ' Cargo.toml | sed -E 's/.*"([^"]+)".*/\1/')"
DEB_ARCH="$(dpkg --print-architecture 2>/dev/null || echo amd64)"
STAGE_DIR="$(mktemp -d)"
trap 'rm -rf "$STAGE_DIR"' EXIT

PKG_DIR="${STAGE_DIR}/aksharam_${VERSION}_${DEB_ARCH}"
mkdir -p "${PKG_DIR}/DEBIAN"
mkdir -p "${PKG_DIR}/usr/bin"
mkdir -p "${PKG_DIR}/usr/share/applications"
mkdir -p "${PKG_DIR}/usr/share/metainfo"
mkdir -p "${PKG_DIR}/usr/share/doc/aksharam"

install -m755 "$BIN_PATH" "${PKG_DIR}/usr/bin/aksharam"
strip --strip-unneeded "${PKG_DIR}/usr/bin/aksharam" 2>/dev/null || true
install -m644 "packaging/linux/io.github.s488u.aksharam.desktop" "${PKG_DIR}/usr/share/applications/io.github.s488u.aksharam.desktop"
install -m644 "packaging/linux/io.github.s488u.aksharam.metainfo.xml" "${PKG_DIR}/usr/share/metainfo/io.github.s488u.aksharam.metainfo.xml"

for size in 16 32 48 64 128 256 512; do
  mkdir -p "${PKG_DIR}/usr/share/icons/hicolor/${size}x${size}/apps"
  install -m644 \
    "assets/icons/hicolor/${size}x${size}/apps/aksharam.png" \
    "${PKG_DIR}/usr/share/icons/hicolor/${size}x${size}/apps/aksharam.png"
done

cat > "${PKG_DIR}/usr/share/doc/aksharam/copyright" <<'EOF'
Format: https://www.debian.org/doc/packaging-manuals/copyright-format/1.0/
Upstream-Name: aksharam
Source: https://github.com/S488U/aksharam

Files: *
Copyright: 2026 S488U
License: MIT
EOF

INSTALLED_SIZE="$(du -sk "${PKG_DIR}/usr" | awk '{print $1}')"

cat > "${PKG_DIR}/DEBIAN/control" <<EOF
Package: aksharam
Version: ${VERSION}
Section: editors
Priority: optional
Architecture: ${DEB_ARCH}
Installed-Size: ${INSTALLED_SIZE}
Maintainer: S488U <https://github.com/S488U/aksharam>
Homepage: https://github.com/S488U/aksharam
Depends: libc6 (>= 2.35), libfontconfig1, libfreetype6, libxcb1, libxkbcommon0, libxkbcommon-x11-0
Description: Fast, modern daily-use Text Editor built with Rust and GPUI
 Aksharam is a clean, high-speed Text Editor featuring multi-tab editing,
 a Vault explorer with live filesystem watching, theme presets with custom
 accents, debounced auto-save, session restore, and lightweight Markdown preview.
EOF

mkdir -p dist
OUT_DEB="dist/aksharam_${VERSION}_${DEB_ARCH}.deb"
dpkg-deb --root-owner-group --build "$PKG_DIR" "$OUT_DEB"
echo "Built ${OUT_DEB}"
