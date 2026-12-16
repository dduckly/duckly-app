#!/usr/bin/env bash
# Puts Duckly.app in a disk image with a link to /Applications, so installing is one drag
# in Finder (decision 018). The window is small (520 x 320), with a background that
# points from Duckly to Applications (packaging/macos/background*.png).
#
#   scripts/dmg-macos.sh [input.app] [output.dmg]
#   defaults: target/Duckly.app  target/Duckly.dmg
#
# Needs macOS (hdiutil, tiffutil, osascript). Finder lays out the window through
# AppleScript; where Finder cannot be scripted, the image is made without the layout.
set -euo pipefail
cd "$(dirname "$0")/.."

app=${1:-target/Duckly.app}
dmg=${2:-target/Duckly.dmg}
background=packaging/macos

# Window size and icon centres; the background is drawn for them.
width=520
height=320
icon_size=112
app_x=130
apps_x=390
icons_y=140

if [ ! -d "$app" ]; then
  echo "missing: $app  ->  scripts/bundle-macos.sh first" >&2
  exit 1
fi

work=$(mktemp -d "${TMPDIR:-/tmp}/duckly-dmg.XXXXXX")
mount=""
cleanup() {
  [ -n "$mount" ] && hdiutil detach "$mount" -quiet -force >/dev/null 2>&1 || true
  rm -rf "$work"
}
trap cleanup EXIT

stage="$work/stage"
mkdir -p "$stage/.background"
# The app is copied with ditto, so its signature stays intact.
ditto "$app" "$stage/Duckly.app"
ln -s /Applications "$stage/Applications"
# One file for both screens: Finder picks the sharp one on Retina.
tiffutil -cathidpicheck "$background/background.png" "$background/background@2x.png" \
  -out "$stage/.background/background.tiff" >/dev/null
if [ -f "$app/Contents/Resources/Duckly.icns" ]; then
  cp "$app/Contents/Resources/Duckly.icns" "$stage/.VolumeIcon.icns"
fi

# A writable image first, laid out by Finder, then compressed.
hdiutil create -volname "Duckly" -srcfolder "$stage" -fs HFS+ -format UDRW -ov \
  "$work/rw.dmg" >/dev/null
mount=$(hdiutil attach "$work/rw.dmg" -readwrite -noverify -noautoopen \
  | awk -F '\t' '/\/Volumes\// { print $NF; exit }')
if [ -z "$mount" ]; then
  echo "could not mount the image" >&2
  exit 1
fi

# The volume shows the app's icon, where SetFile (Xcode's tools) is there.
if [ -f "$mount/.VolumeIcon.icns" ] && command -v SetFile >/dev/null 2>&1; then
  SetFile -a C "$mount" || true
fi

right=$((200 + width))
bottom=$((120 + height))
if ! osascript >/dev/null <<OSA
tell application "Finder"
  set theDisk to (POSIX file "$mount" as alias)
  open theDisk
  set theWindow to container window of theDisk
  set current view of theWindow to icon view
  set toolbar visible of theWindow to false
  set statusbar visible of theWindow to false
  set bounds of theWindow to {200, 120, $right, $bottom}
  set options to icon view options of theWindow
  set arrangement of options to not arranged
  set icon size of options to $icon_size
  set text size of options to 13
  set background picture of options to file ".background:background.tiff" of theDisk
  set position of item "Duckly.app" of theDisk to {$app_x, $icons_y}
  set position of item "Applications" of theDisk to {$apps_x, $icons_y}
  close theWindow
  open theDisk
  update theDisk without registering applications
  delay 1
  close container window of theDisk
end tell
OSA
then
  echo "warning: Finder could not lay out the window; the image has no background" >&2
fi

# Finder writes .DS_Store when it closes the window; wait for it before detaching.
sync
sleep 2
hdiutil detach "$mount" -quiet
mount=""

rm -f "$dmg"
hdiutil convert "$work/rw.dmg" -format UDZO -imagekey zlib-level=9 -o "$dmg" >/dev/null
hdiutil verify "$dmg" >/dev/null
echo "$dmg"
