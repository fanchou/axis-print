#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
cd "$ROOT"

VERSION="2.0.0"
VERIFY=0
ARCH_TAG="$(uname -m)"

for arg in "$@"; do
  case "$arg" in
    --verify) VERIFY=1 ;;
    --universal) ARCH_TAG="universal" ;;
    *)
      echo "Unknown option: $arg" >&2
      echo "Usage: ./package-macos.sh [--verify] [--universal]" >&2
      exit 1
      ;;
  esac
done

APP_SRC="$ROOT/build/macos/Build/Products/Release/axis_print.app"
if [[ ! -d "$APP_SRC" ]]; then
  echo "Missing $APP_SRC. Run ./build-macos.sh first." >&2
  exit 1
fi

STAGE_DIR="$(mktemp -d)"
trap 'rm -rf "$STAGE_DIR"' EXIT

PKG_DIR="$STAGE_DIR/AXIS-Print-v${VERSION}-macOS-${ARCH_TAG}"
mkdir -p "$PKG_DIR"
ditto "$APP_SRC" "$PKG_DIR/AXIS PRINT.app"
cp -f "$ROOT/README.md" "$PKG_DIR/"
cp -R "$ROOT/examples" "$PKG_DIR/"

mkdir -p "$ROOT/build"
ZIP_OUT="$ROOT/build/AXIS-Print-v${VERSION}-macOS-${ARCH_TAG}.zip"
DMG_OUT="$ROOT/build/AXIS-Print-v${VERSION}-macOS-${ARCH_TAG}.dmg"
rm -f "$ZIP_OUT" "$DMG_OUT"

echo "==> Creating portable zip: $ZIP_OUT"
ditto -c -k --sequesterRsrc --keepParent "$PKG_DIR" "$ZIP_OUT"

echo "==> Creating disk image: $DMG_OUT"
DMG_STAGE="$STAGE_DIR/dmg"
mkdir -p "$DMG_STAGE"
ditto "$APP_SRC" "$DMG_STAGE/AXIS PRINT.app"
ln -s /Applications "$DMG_STAGE/Applications"
hdiutil create -volname "AXIS PRINT ${VERSION}" -srcfolder "$DMG_STAGE" -ov -format UDZO "$DMG_OUT" >/dev/null

if [[ "$VERIFY" -eq 1 ]]; then
  echo "==> Verifying unpacked macOS app (--preview --verify)..."
  CHECK_DIR="$STAGE_DIR/check"
  mkdir -p "$CHECK_DIR"
  ditto -x -k "$ZIP_OUT" "$CHECK_DIR"
  BIN="$CHECK_DIR/AXIS-Print-v${VERSION}-macOS-${ARCH_TAG}/AXIS PRINT.app/Contents/MacOS/axis_print"
  "$BIN" --preview --verify
  BIN_DIR="$(dirname "$BIN")"
  if [[ ! -f "$BIN_DIR/check.txt" ]]; then
    echo "Verification failed: check.txt missing" >&2
    exit 1
  fi
  cat "$BIN_DIR/check.txt"
fi

(
  cd "$ROOT/build"
  shasum -a 256 "$(basename "$ZIP_OUT")" "$(basename "$DMG_OUT")" > SHA256SUMS-macos.txt
)
cat "$ROOT/build/SHA256SUMS-macos.txt"
