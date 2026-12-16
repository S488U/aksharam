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
ARCH="$(uname -m)"
STAGE_DIR="$(mktemp -d)"
trap 'rm -rf "$STAGE_DIR"' EXIT

APPDIR="${STAGE_DIR}/Aksharam.AppDir"
mkdir -p "${APPDIR}/usr/bin"
mkdir -p "${APPDIR}/usr/share/applications"
mkdir -p "${APPDIR}/usr/share/metainfo"

install -m755 "$BIN_PATH" "${APPDIR}/usr/bin/aksharam"
strip --strip-unneeded "${APPDIR}/usr/bin/aksharam" 2>/dev/null || true
install -m644 "packaging/linux/io.github.s488u.aksharam.desktop" "${APPDIR}/usr/share/applications/io.github.s488u.aksharam.desktop"
install -m644 "packaging/linux/io.github.s488u.aksharam.desktop" "${APPDIR}/io.github.s488u.aksharam.desktop"
install -m644 "packaging/linux/io.github.s488u.aksharam.metainfo.xml" "${APPDIR}/usr/share/metainfo/io.github.s488u.aksharam.metainfo.xml"

for size in 16 32 48 64 128 256 512; do
  mkdir -p "${APPDIR}/usr/share/icons/hicolor/${size}x${size}/apps"
  install -m644 \
    "assets/icons/hicolor/${size}x${size}/apps/aksharam.png" \
    "${APPDIR}/usr/share/icons/hicolor/${size}x${size}/apps/aksharam.png"
done

install -m644 "assets/icons/hicolor/256x256/apps/aksharam.png" "${APPDIR}/aksharam.png"
ln -sf "aksharam.png" "${APPDIR}/.DirIcon"

cat > "${APPDIR}/AppRun" <<'EOF'
#!/bin/sh
HERE="$(dirname "$(readlink -f "$0")")"
export PATH="$HERE/usr/bin:$PATH"
exec "$HERE/usr/bin/aksharam" "$@"
EOF
chmod +x "${APPDIR}/AppRun"

mkdir -p dist
TOOL_BIN="$(command -v appimagetool || true)"
if [[ -z "$TOOL_BIN" ]]; then
  mkdir -p dist/.tools
  TOOL_BIN="dist/.tools/appimagetool-${ARCH}.AppImage"
  if [[ ! -x "$TOOL_BIN" ]]; then
    curl -fsSL \
      "https://github.com/AppImage/appimagetool/releases/download/continuous/appimagetool-${ARCH}.AppImage" \
      -o "$TOOL_BIN"
    chmod +x "$TOOL_BIN"
  fi
fi

OUT_APPIMAGE="dist/Aksharam-${VERSION}-${ARCH}.AppImage"
ARCH="$ARCH" APPIMAGE_EXTRACT_AND_RUN=1 "$TOOL_BIN" "$APPDIR" "$OUT_APPIMAGE"
chmod +x "$OUT_APPIMAGE"
echo "Built ${OUT_APPIMAGE}"
