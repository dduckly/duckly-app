#!/usr/bin/env bash
# Wraps the macOS binary in Duckly.app, so Finder opens it as an app instead of running it
# in Terminal (decision 006). The version comes from Cargo.toml.
#
#   scripts/bundle-macos.sh [binary] [output.app]
#   defaults: target/release/duckly-app  target/Duckly.app
#
# With LIBMPV_DIR set to an unpacked libmpv build (scripts/fetch-libmpv.sh, decision 013),
# libmpv goes to Contents/Frameworks, where the app looks for it, and its licenses to
# Contents/Resources/licenses. Without it the app plays in external players.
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

cp LICENSE THIRD-PARTY-NOTICES.md "$app/Contents/Resources/"
if [ -n "${LIBMPV_DIR:-}" ]; then
  mkdir -p "$app/Contents/Frameworks" "$app/Contents/Resources/licenses"
  cp "$LIBMPV_DIR"/*.dylib "$app/Contents/Frameworks/"
  cp -R "$LIBMPV_DIR/licenses/." "$app/Contents/Resources/licenses/"
  cp "$LIBMPV_DIR/BUILD-INFO.txt" "$app/Contents/Resources/licenses/libmpv-BUILD-INFO.txt"
  echo "==> libmpv bundled: $(ls "$app/Contents/Frameworks")"
else
  echo "==> no LIBMPV_DIR: the built-in player needs a libmpv on this Mac"
fi

# Signed ad hoc (no Apple identity yet): Apple silicon runs no unsigned code, and the
# libraries are signed before the bundle that holds them. Extended attributes go first
# (codesign refuses "detritus"), and the result is checked, because a broken signature
# makes macOS call the downloaded app "damaged" instead of offering "Open Anyway".
if command -v codesign >/dev/null 2>&1; then
  xattr -cr "$app"
  for library in "$app"/Contents/Frameworks/*.dylib; do
    [ -e "$library" ] && codesign --force --sign - --timestamp=none "$library"
  done
  codesign --force --sign - --timestamp=none "$app"
  codesign --verify --deep --strict --verbose=2 "$app"
fi

echo "==> $app (version $version)"
