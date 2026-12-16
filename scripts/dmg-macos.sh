#!/usr/bin/env bash
# Puts Duckly.app in a disk image with a link to /Applications, so installing is one drag
# in Finder (decision 018).
#
#   scripts/dmg-macos.sh [input.app] [output.dmg]
#   defaults: target/Duckly.app  target/Duckly.dmg
#
# Needs hdiutil (macOS). The app keeps its signature: it is copied with ditto.
set -euo pipefail
cd "$(dirname "$0")/.."

app=${1:-target/Duckly.app}
dmg=${2:-target/Duckly.dmg}

if [ ! -d "$app" ]; then
  echo "missing: $app  ->  scripts/bundle-macos.sh first" >&2
  exit 1
fi

stage=$(mktemp -d "${TMPDIR:-/tmp}/duckly-dmg.XXXXXX")
trap 'rm -rf "$stage"' EXIT

ditto "$app" "$stage/Duckly.app"
ln -s /Applications "$stage/Applications"

rm -f "$dmg"
hdiutil create \
  -volname "Duckly" \
  -srcfolder "$stage" \
  -fs HFS+ \
  -format UDZO \
  -imagekey zlib-level=9 \
  "$dmg"
hdiutil verify "$dmg"
echo "$dmg"
