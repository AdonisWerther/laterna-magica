#!/usr/bin/env bash
set -euo pipefail

VERSION="${1:-1.2.0}"
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"

echo "=== Building Laterna Magica v${VERSION} (macOS) ==="
npm --prefix ui-tauri run build
cargo build --release -p laterna-tauri --bin laterna-tauri
cargo build --release -p spektrafilm-cli --bin spektrafilm
cargo build --release --features precision-f64 -p spektrafilm-cli --bin spektrafilm-f64

APP_DIR="$ROOT/dist/Laterna Magica.app"
CONTENTS="$APP_DIR/Contents"
MACOS_DIR="$CONTENTS/MacOS"
RES_DIR="$CONTENTS/Resources"

rm -rf "$APP_DIR"
mkdir -p "$MACOS_DIR" "$RES_DIR"

cp "target/release/laterna-tauri" "$MACOS_DIR/LaternaMagica"
cp "target/release/spektrafilm" "$MACOS_DIR/spektrafilm-cli"
cp "target/release/spektrafilm-f64" "$MACOS_DIR/spektrafilm-f64"
chmod +x "$MACOS_DIR/LaternaMagica" "$MACOS_DIR/spektrafilm-cli" "$MACOS_DIR/spektrafilm-f64"

cp -R "data" "$RES_DIR/data"
cp "assets/icon/laterna_magica.icns" "$RES_DIR/laterna_magica.icns"
cp "LICENSE" "$RES_DIR/LICENSE.txt"
cp "data/license/SPEKTRAFILM_LICENSE.txt" "$RES_DIR/SPEKTRAFILM_LICENSE.txt"
cp "data/license/FOTUFILM_LICENSE.txt" "$RES_DIR/FOTUFILM_LICENSE.txt"
cp "data/license/NEGS_PROFILES_CHANGELOG.txt" "$RES_DIR/NEGS_PROFILES_CHANGELOG.txt"
if [ -f "THIRD_PARTY_NOTICES.md" ]; then
  cp "THIRD_PARTY_NOTICES.md" "$RES_DIR/THIRD_PARTY_NOTICES.md"
fi

# Optionally bundle FFmpeg only if portable (no Homebrew/local dynamic dylib deps)
if [ -n "${MACOS_FFMPEG_DIR:-}" ] && [ -x "$MACOS_FFMPEG_DIR/ffmpeg" ] && [ -x "$MACOS_FFMPEG_DIR/ffprobe" ]; then
  mkdir -p "$RES_DIR/ffmpeg"
  cp -R "$MACOS_FFMPEG_DIR"/. "$RES_DIR/ffmpeg/"
  chmod +x "$RES_DIR/ffmpeg/ffmpeg" "$RES_DIR/ffmpeg/ffprobe"
elif command -v ffmpeg >/dev/null 2>&1 && command -v ffprobe >/dev/null 2>&1; then
  FF_BIN="$(command -v ffmpeg)"
  FP_BIN="$(command -v ffprobe)"
  if command -v otool >/dev/null 2>&1 && otool -L "$FF_BIN" "$FP_BIN" 2>/dev/null | grep -Eq '/opt/homebrew/|/usr/local/opt/'; then
    echo "INFO: Skipping dynamic Homebrew FFmpeg bundle (would fail on Macs without Homebrew)."
  else
    mkdir -p "$RES_DIR/ffmpeg"
    cp "$FF_BIN" "$RES_DIR/ffmpeg/ffmpeg"
    cp "$FP_BIN" "$RES_DIR/ffmpeg/ffprobe"
    chmod +x "$RES_DIR/ffmpeg/ffmpeg" "$RES_DIR/ffmpeg/ffprobe"
  fi
fi

# Bundle ONNX Runtime (CoreML) for AI Depth Bokeh if staged or downloadable
ORT_DYLIB="$ROOT/packaging/onnxruntime/libonnxruntime.dylib"
if [ ! -f "$ORT_DYLIB" ] && [ "$(uname -m)" = "arm64" ]; then
  echo "INFO: Attempting best-effort staging of onnxruntime-osx-arm64-1.22.1..."
  ORT_TMP="$(mktemp -d)"
  if curl -fL --retry 2 --retry-delay 2 -sS -o "$ORT_TMP/ort.tgz" \
      "https://github.com/microsoft/onnxruntime/releases/download/v1.22.1/onnxruntime-osx-arm64-1.22.1.tgz"; then
    if tar -xzf "$ORT_TMP/ort.tgz" -C "$ORT_TMP"; then
      FOUND_DYLIB="$(find "$ORT_TMP" -type f \( -name 'libonnxruntime.[0-9]*.dylib' -o -name 'libonnxruntime.dylib' \) | head -n 1 || true)"
      if [ -n "$FOUND_DYLIB" ]; then
        mkdir -p "$ROOT/packaging/onnxruntime"
        cp "$FOUND_DYLIB" "$ORT_DYLIB"
      fi
    fi
  else
    echo "WARN: Could not download onnxruntime-osx-arm64-1.22.1.tgz; continuing without bundled CoreML runtime."
  fi
  rm -rf "$ORT_TMP"
fi
if [ -f "$ORT_DYLIB" ]; then
  mkdir -p "$CONTENTS/Frameworks"
  cp "$ORT_DYLIB" "$CONTENTS/Frameworks/libonnxruntime.dylib"
fi

cat > "$CONTENTS/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key>
  <string>Laterna Magica</string>
  <key>CFBundleDisplayName</key>
  <string>Laterna Magica</string>
  <key>CFBundleIdentifier</key>
  <string>de.spektrafilm.laternamagica</string>
  <key>CFBundleVersion</key>
  <string>${VERSION}</string>
  <key>CFBundleShortVersionString</key>
  <string>${VERSION}</string>
  <key>CFBundleExecutable</key>
  <string>LaternaMagica</string>
  <key>CFBundleIconFile</key>
  <string>laterna_magica.icns</string>
  <key>CFBundlePackageType</key>
  <string>APPL</string>
  <key>LSMinimumSystemVersion</key>
  <string>13.0</string>
  <key>NSHighResolutionCapable</key>
  <true/>
</dict>
</plist>
EOF

if command -v codesign >/dev/null 2>&1; then
  if [ -f "$CONTENTS/Frameworks/libonnxruntime.dylib" ]; then
    codesign --force -s - "$CONTENTS/Frameworks/libonnxruntime.dylib"
  fi
  codesign --force -s - "$MACOS_DIR/spektrafilm-cli"
  codesign --force -s - "$MACOS_DIR/spektrafilm-f64"
  codesign --force --entitlements "$ROOT/crates/laterna-tauri/Entitlements.plist" -s - "$MACOS_DIR/LaternaMagica"
  codesign --force --entitlements "$ROOT/crates/laterna-tauri/Entitlements.plist" -s - "$APP_DIR"
  codesign --verify --strict "$APP_DIR"
fi

ARCH="$(uname -m)"
DMG_PATH="$ROOT/dist/LaternaMagica-v${VERSION}-macos-${ARCH}.dmg"
DMG_STAGE="$ROOT/dist/dmg-stage"
rm -rf "$DMG_STAGE" "$DMG_PATH"
mkdir -p "$DMG_STAGE"
cp -R "$APP_DIR" "$DMG_STAGE/Laterna Magica.app"
ln -s /Applications "$DMG_STAGE/Applications"
for attempt in 1 2 3; do
  if hdiutil create -volname "Laterna Magica" -srcfolder "$DMG_STAGE" -ov -format UDZO "$DMG_PATH"; then
    break
  fi
  if [ "$attempt" -eq 3 ]; then
    echo "ERROR: hdiutil create failed after 3 attempts" >&2
    rm -rf "$DMG_STAGE"
    exit 1
  fi
  echo "WARN: hdiutil attempt $attempt failed, retrying in 3s..."
  sleep 3
done
rm -rf "$DMG_STAGE"
echo "DONE: Created $DMG_PATH"
