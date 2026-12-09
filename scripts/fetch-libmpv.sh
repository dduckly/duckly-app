#!/usr/bin/env bash
# Downloads the libmpv build for one Rust target from this repository's GitHub release
# named in packaging/libmpv/versions.env, checks its sha256 and unpacks it (decision 013).
#
#   scripts/fetch-libmpv.sh <rust target> <folder>
#
# Needs the GitHub CLI with a token (GH_TOKEN), as on GitHub Actions. The release is made
# by the libmpv workflow (.github/workflows/libmpv.yml).
set -euo pipefail
cd "$(dirname "$0")/.."
source packaging/libmpv/versions.env

target=${1:?rust target, e.g. aarch64-apple-darwin}
dest=${2:?folder to unpack into}

case "$target" in
  aarch64-apple-darwin) platform=macos-arm64 ;;
  x86_64-pc-windows-msvc | x86_64-pc-windows-gnu) platform=windows-x64 ;;
  aarch64-pc-windows-msvc) platform=windows-arm64 ;;
  *)
    echo "no libmpv build for $target" >&2
    exit 1
    ;;
esac

asset="libmpv-$platform.tar.gz"
download=$(mktemp -d)
echo "==> $LIBMPV_RELEASE / $asset"
if ! gh release download "$LIBMPV_RELEASE" ${GITHUB_REPOSITORY:+--repo "$GITHUB_REPOSITORY"} \
  --dir "$download" \
  --pattern "$asset" --pattern "$asset.sha256"; then
  echo "The release $LIBMPV_RELEASE has no $asset. Build it first: push the tag" >&2
  echo "$LIBMPV_RELEASE, which runs the libmpv workflow (decision 013)." >&2
  exit 1
fi
(
  cd "$download"
  if command -v shasum >/dev/null 2>&1; then
    shasum -a 256 -c "$asset.sha256"
  else
    sha256sum -c "$asset.sha256"
  fi
)
mkdir -p "$dest"
tar -xzf "$download/$asset" -C "$dest"
rm -rf "$download"
echo "==> unpacked into $dest"
ls "$dest"
