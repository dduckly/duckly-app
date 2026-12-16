#!/usr/bin/env bash
# Puts Duckly.app in a disk image with a link to /Applications, so installing is one drag
# in Finder (decision 018). The window is small (520 x 320), with a background that
# points from Duckly to Applications (packaging/macos/background*.png).
#
#   scripts/dmg-macos.sh [input.app] [output.dmg]
#   defaults: target/Duckly.app  target/Duckly.dmg
#
# The layout needs dmgbuild (`pipx install dmgbuild`); it writes Finder's settings itself,
# without scripting Finder. Without it the image is plain: the app and the link only.
set -euo pipefail
cd "$(dirname "$0")/.."

app=${1:-target/Duckly.app}
dmg=${2:-target/Duckly.dmg}

if [ ! -d "$app" ]; then
  echo "missing: $app  ->  scripts/bundle-macos.sh first" >&2
  exit 1
fi

work=$(mktemp -d "${TMPDIR:-/tmp}/duckly-dmg.XXXXXX")
trap 'rm -rf "$work"' EXIT
rm -f "$dmg"

# pipx puts dmgbuild in ~/.local/bin, which is not always on PATH.
PATH="$PATH:$HOME/.local/bin"
if command -v dmgbuild >/dev/null 2>&1; then
  # One file for both screens: Finder picks the sharp one on Retina.
  tiffutil -cathidpicheck packaging/macos/background.png packaging/macos/background@2x.png \
    -out "$work/background.tiff" >/dev/null 2>&1
  dmgbuild -s packaging/macos/dmg-settings.py \
    -D app="$app" -D background="$work/background.tiff" \
    "Duckly" "$dmg"
else
  echo "warning: no dmgbuild (pipx install dmgbuild): a plain image without the layout" >&2
  stage="$work/stage"
  mkdir -p "$stage"
  # The app is copied with ditto, so its signature stays intact.
  ditto "$app" "$stage/Duckly.app"
  ln -s /Applications "$stage/Applications"
  hdiutil create -volname "Duckly" -srcfolder "$stage" -fs HFS+ -format UDZO \
    -imagekey zlib-level=9 "$dmg" >/dev/null 2>&1
fi
hdiutil verify "$dmg" >/dev/null 2>&1
echo "$dmg"
