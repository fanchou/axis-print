#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
cd "$ROOT"

UNIVERSAL=0
OFFLINE=0
RUN_APP=0

for arg in "$@"; do
  case "$arg" in
    --universal) UNIVERSAL=1 ;;
    --offline) OFFLINE=1 ;;
    --run) RUN_APP=1 ;;
    *)
      echo "Unknown option: $arg" >&2
      echo "Usage: ./build-macos.sh [--universal] [--offline] [--run]" >&2
      exit 1
      ;;
  esac
done

echo "==> Building Rust native engine (Metal + wgpu)..."
DYLIB_SRC=""
if [[ "$UNIVERSAL" -eq 1 ]]; then
  rustup target add aarch64-apple-darwin x86_64-apple-darwin >/dev/null 2>&1 || true
  cargo build --manifest-path native/Cargo.toml --locked --release --target aarch64-apple-darwin
  cargo build --manifest-path native/Cargo.toml --locked --release --target x86_64-apple-darwin
  mkdir -p native/target/universal/release
  lipo -create \
    native/target/aarch64-apple-darwin/release/libaxis_print_engine.dylib \
    native/target/x86_64-apple-darwin/release/libaxis_print_engine.dylib \
    -output native/target/universal/release/libaxis_print_engine.dylib
  DYLIB_SRC="native/target/universal/release/libaxis_print_engine.dylib"
else
  cargo build --manifest-path native/Cargo.toml --locked --release
  DYLIB_SRC="native/target/release/libaxis_print_engine.dylib"
fi

echo "==> Running Flutter pub get & macOS release build..."
if [[ "$OFFLINE" -eq 1 ]]; then
  flutter pub get --offline
else
  flutter pub get
fi
flutter build macos --release --no-pub --no-tree-shake-icons

APP_PATH="$ROOT/build/macos/Build/Products/Release/axis_print.app"
if [[ ! -d "$APP_PATH" ]]; then
  echo "Expected macOS app bundle not found at: $APP_PATH" >&2
  exit 1
fi

echo "==> Embedding libaxis_print_engine.dylib into app bundle..."
FRAMEWORKS_DIR="$APP_PATH/Contents/Frameworks"
mkdir -p "$FRAMEWORKS_DIR"
cp -f "$DYLIB_SRC" "$FRAMEWORKS_DIR/libaxis_print_engine.dylib"
install_name_tool -id "@rpath/libaxis_print_engine.dylib" "$FRAMEWORKS_DIR/libaxis_print_engine.dylib"

echo "==> Ad-hoc code signing embedded engine and app bundle..."
codesign --force --sign - "$FRAMEWORKS_DIR/libaxis_print_engine.dylib"
codesign --force --deep --sign - "$APP_PATH"

echo "Built macOS release app: $APP_PATH"
if [[ "$RUN_APP" -eq 1 ]]; then
  open "$APP_PATH"
fi
