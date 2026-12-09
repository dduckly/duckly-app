#!/usr/bin/env bash
# Wraps the macOS binary in Duckly.app, so Finder opens it as an app instead of running it
# in Terminal (decision 006). The version comes from Cargo.toml.
#
#   scripts/bundle-macos.sh [binary] [output.app]
#   defaults: target/release/duckly-app  target/Duckly.app
#
# libmpv for the built-in player is not bundled yet (decision 012); when it is, it goes to
# Contents/Frameworks, where the app already looks for it.
set -euo pipefail
cd "$(dirname "$0")/.."

binary=${1:-target/release/duckly-app}
app=${2:-target/Duckly.app}
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n 1)

if [ ! -f "$binary" ]; then
  echo "missing: $binary  ->  cargo build --release first" >&2
  exit 1
fi

rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp "$binary" "$app/Contents/MacOS/duckly-app"
chmod 755 "$app/Contents/MacOS/duckly-app"

cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key>
  <string>Duckly</string>
  <key>CFBundleDisplayName</key>
  <string>Duckly</string>
  <key>CFBundleIdentifier</key>
  <string>io.github.dduckly.duckly</string>
  <key>CFBundleExecutable</key>
  <string>duckly-app</string>
  <key>CFBundlePackageType</key>
  <string>APPL</string>
  <key>CFBundleVersion</key>
  <string>${version}</string>
  <key>CFBundleShortVersionString</key>
  <string>${version}</string>
  <key>LSMinimumSystemVersion</key>
  <string>11.0</string>
  <key>LSApplicationCategoryType</key>
  <string>public.app-category.entertainment</string>
  <key>NSHighResolutionCapable</key>
  <true/>
</dict>
</plist>
PLIST

echo "==> $app (version $version)"
