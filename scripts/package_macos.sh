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

# Optionally bundle Homebrew FFmpeg and ONNX Runtime if present on build host
if command -v ffmpeg >/dev/null 2>&1 && command -v ffprobe >/dev/null 2>&1; then
  mkdir -p "$RES_DIR/ffmpeg"
  cp "$(command -v ffmpeg)" "$RES_DIR/ffmpeg/ffmpeg"
  cp "$(command -v ffprobe)" "$RES_DIR/ffmpeg/ffprobe"
  chmod +x "$RES_DIR/ffmpeg/ffmpeg" "$RES_DIR/ffmpeg/ffprobe"
fi
if [ -f "$ROOT/packaging/onnxruntime/libonnxruntime.dylib" ]; then
  cp "$ROOT/packaging/onnxruntime/libonnxruntime.dylib" "$RES_DIR/libonnxruntime.dylib"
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
  codesign --force --deep --entitlements "$ROOT/crates/laterna-tauri/Entitlements.plist" -s - "$APP_DIR"
fi

ARCH="$(uname -m)"
DMG_PATH="$ROOT/dist/LaternaMagica-v${VERSION}-macos-${ARCH}.dmg"
rm -f "$DMG_PATH"
mkdir -p "$ROOT/dist"
hdiutil create -volname "Laterna Magica" -srcfolder "$APP_DIR" -ov -format UDZO "$DMG_PATH"
echo "DONE: Created $DMG_PATH"
