#!/usr/bin/env bash
# Builds macOS .app bundles and .dmg installers for the requested target(s).
# Usage on macOS with Xcode command line tools:
#   bash scripts/build_macos.sh                              # arm64 + x64
#   bash scripts/build_macos.sh aarch64-apple-darwin arm64   # one target
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"

VERSION="${VERSION:-0.1.0}"
OUT="$ROOT/dist/macos"
TARGET_DIR="${CARGO_TARGET_DIR:-$ROOT/target}"
mkdir -p "$OUT"

if ! command -v xcrun >/dev/null 2>&1 || ! command -v hdiutil >/dev/null 2>&1; then
  echo "build_macos.sh must run on macOS with Xcode command line tools" >&2
  exit 1
fi

build_arch() {
  local target="$1"
  local arch="$2"
  echo "== Building RuTree for $target (macos-$arch)"
  cargo build --release -p rt-app --locked --target "$target"

  local stage="$OUT/stage-$arch"
  local app="$stage/RuTree.app"
  rm -rf "$stage"
  mkdir -p "$app/Contents/MacOS" \
    "$app/Contents/Resources/assets/fonts" \
    "$app/Contents/Resources/assets/images"

  cp "$TARGET_DIR/$target/release/rutree" "$app/Contents/MacOS/RuTree"
  chmod +x "$app/Contents/MacOS/RuTree"
  cp assets/fonts/JetBrainsMono.ttf assets/fonts/README.md \
    "$app/Contents/Resources/assets/fonts/"
  cp assets/images/logo.png assets/images/logo.ico \
    "$app/Contents/Resources/assets/images/"

  local iconset="$OUT/RuTree-$arch.iconset"
  rm -rf "$iconset"
  mkdir -p "$iconset"
  local src="assets/images/logo.png"
  sips -z 16 16 "$src" --out "$iconset/icon_16x16.png" >/dev/null
  sips -z 32 32 "$src" --out "$iconset/icon_16x16@2x.png" >/dev/null
  sips -z 32 32 "$src" --out "$iconset/icon_32x32.png" >/dev/null
  sips -z 64 64 "$src" --out "$iconset/icon_32x32@2x.png" >/dev/null
  sips -z 128 128 "$src" --out "$iconset/icon_128x128.png" >/dev/null
  sips -z 256 256 "$src" --out "$iconset/icon_128x128@2x.png" >/dev/null
  sips -z 256 256 "$src" --out "$iconset/icon_256x256.png" >/dev/null
  sips -z 512 512 "$src" --out "$iconset/icon_256x256@2x.png" >/dev/null
  sips -z 512 512 "$src" --out "$iconset/icon_512x512.png" >/dev/null
  sips -z 1024 1024 "$src" --out "$iconset/icon_512x512@2x.png" >/dev/null
  iconutil -c icns "$iconset" -o "$app/Contents/Resources/RuTree.icns"
  rm -rf "$iconset"

  cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleDevelopmentRegion</key><string>zh_CN</string>
  <key>CFBundleDisplayName</key><string>RuTree</string>
  <key>CFBundleExecutable</key><string>RuTree</string>
  <key>CFBundleIconFile</key><string>RuTree.icns</string>
  <key>CFBundleIdentifier</key><string>com.rutree.app</string>
  <key>CFBundleInfoDictionaryVersion</key><string>6.0</string>
  <key>CFBundleName</key><string>RuTree</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>${VERSION}</string>
  <key>CFBundleVersion</key><string>${VERSION}</string>
  <key>LSMinimumSystemVersion</key><string>12.0</string>
  <key>NSHighResolutionCapable</key><true/>
  <key>NSPrincipalClass</key><string>NSApplication</string>
</dict>
</plist>
PLIST
  printf 'APPL????' > "$app/Contents/PkgInfo"

  # Ad-hoc signature: the build is not Developer ID signed/notarized, but an
  # ad-hoc signature lets the app run after the user approves it in Gatekeeper.
  codesign --force --deep --sign - "$app"

  ln -s /Applications "$stage/Applications"
  local dmg="$OUT/RuTree-${VERSION}-macos-${arch}.dmg"
  rm -f "$dmg"
  hdiutil create -volname "RuTree ${VERSION}" -srcfolder "$stage" \
    -ov -format UDZO "$dmg" >/dev/null
  rm -rf "$stage"
  echo "Built $dmg ($(du -h "$dmg" | cut -f1))"
}

if [ "$#" -ge 1 ]; then
  build_arch "$1" "${2:?arch label required (arm64|x64)}"
else
  build_arch aarch64-apple-darwin arm64
  build_arch x86_64-apple-darwin x64
fi
