#!/usr/bin/env bash
set -euo pipefail

usage() {
  cat <<'EOF'
Usage:
  check-glibc.sh [BINARY_PATH] [MAX_GLIBC_VERSION]
  check-glibc.sh --appimage <APPIMAGE_PATH> [MAX_GLIBC_VERSION]
  check-glibc.sh --deb <DEB_PATH> [MAX_GLIBC_VERSION]
  check-glibc.sh --pacman <PKG_PATH> [MAX_GLIBC_VERSION]

Verifies that the target ELF binary does not require any GLIBC symbol version
newer than MAX_GLIBC_VERSION (default: 2.35).
EOF
}

version_le() {
  local ver="$1"
  local max_ver="$2"
  [[ "$(printf '%s\n%s\n' "$ver" "$max_ver" | sort -V | tail -n1)" == "$max_ver" ]]
}

check_elf_binary() {
  local bin_path="$1"
  local max_glibc="$2"

  if [[ ! -f "$bin_path" ]]; then
    echo "ERROR: Binary not found at $bin_path" >&2
    exit 1
  fi

  local version_info
  version_info="$(readelf --version-info "$bin_path")"

  local glibc_versions
  glibc_versions="$(
    printf '%s\n' "$version_info" \
      | grep -oE 'GLIBC_[0-9]+(\.[0-9]+)+' \
      | sed 's/^GLIBC_//' \
      | sort -Vu
  )"

  if [[ -z "$glibc_versions" ]]; then
    echo "ERROR: No GLIBC version requirements found in $bin_path" >&2
    exit 1
  fi

  local highest_glibc
  highest_glibc="$(printf '%s\n' "$glibc_versions" | tail -n1)"

  echo "Binary: $bin_path"
  echo "Highest required GLIBC version: GLIBC_${highest_glibc} (allowed max: GLIBC_${max_glibc})"

  local failed=0
  while IFS= read -r ver; do
    if ! version_le "$ver" "$max_glibc"; then
      echo "ERROR: $bin_path requires GLIBC_${ver}, exceeding maximum allowed GLIBC_${max_glibc}" >&2
      failed=1
    fi
  done <<< "$glibc_versions"

  if [[ "$failed" -ne 0 ]]; then
    echo "--- Version needs section ---" >&2
    printf '%s\n' "$version_info" | sed -n '/Version needs section/,/^$/p' >&2
    exit 1
  fi

  echo "OK: GLIBC requirements for $bin_path are within <= GLIBC_${max_glibc}"
}

MODE="binary"
TARGET_PATH="${1:-target/release/aksharam}"
MAX_GLIBC="${2:-2.35}"

case "${1:-}" in
  -h|--help)
    usage
    exit 0
    ;;
  --appimage)
    MODE="appimage"
    TARGET_PATH="${2:?Missing AppImage path}"
    MAX_GLIBC="${3:-2.35}"
    ;;
  --deb)
    MODE="deb"
    TARGET_PATH="${2:?Missing .deb path}"
    MAX_GLIBC="${3:-2.35}"
    ;;
  --pacman)
    MODE="pacman"
    TARGET_PATH="${2:?Missing .pkg.tar.zst path}"
    MAX_GLIBC="${3:-2.35}"
    ;;
esac

if [[ "$MODE" == "binary" ]]; then
  check_elf_binary "$TARGET_PATH" "$MAX_GLIBC"
  exit 0
fi

ABS_TARGET="$(readlink -f "$TARGET_PATH")"
if [[ ! -f "$ABS_TARGET" ]]; then
  echo "ERROR: Package not found at $TARGET_PATH" >&2
  exit 1
fi

TMP_DIR="$(mktemp -d)"
trap 'rm -rf "$TMP_DIR"' EXIT

case "$MODE" in
  appimage)
    chmod +x "$ABS_TARGET"
    (
      cd "$TMP_DIR"
      APPIMAGE_EXTRACT_AND_RUN=1 "$ABS_TARGET" --appimage-extract >/dev/null
    )
    BUNDLED_GLIBC="$(
      find "$TMP_DIR/squashfs-root" -maxdepth 4 -type f \
        \( -name 'libc.so*' -o -name 'libm.so*' -o -name 'ld-linux*.so*' -o -name 'libpthread.so*' -o -name 'libdl.so*' -o -name 'librt.so*' -o -name 'libresolv.so*' \)
    )"
    if [[ -n "$BUNDLED_GLIBC" ]]; then
      echo "ERROR: AppImage must not bundle host GLIBC libraries:" >&2
      printf '%s\n' "$BUNDLED_GLIBC" >&2
      exit 1
    fi
    check_elf_binary "$TMP_DIR/squashfs-root/usr/bin/aksharam" "$MAX_GLIBC"
    ;;
  deb)
    dpkg-deb -x "$ABS_TARGET" "$TMP_DIR"
    check_elf_binary "$TMP_DIR/usr/bin/aksharam" "$MAX_GLIBC"
    ;;
  pacman)
    bsdtar -xf "$ABS_TARGET" -C "$TMP_DIR" usr/bin/aksharam
    check_elf_binary "$TMP_DIR/usr/bin/aksharam" "$MAX_GLIBC"
    ;;
esac
