#!/usr/bin/env bash
# Shared by build-macos.sh and build-windows.sh (decision 013). Sourced, not run.
#
# Sets: ROOT, WORK, SRC, PREFIX, JOBS, and the tags of packaging/libmpv/versions.env.

set -euo pipefail

ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)
# shellcheck source=../../packaging/libmpv/versions.env
source "$ROOT/packaging/libmpv/versions.env"

WORK=${LIBMPV_WORK:-$ROOT/target/libmpv-build}
SRC=$WORK/src
PREFIX=$WORK/prefix
mkdir -p "$SRC" "$PREFIX"

step() {
  echo
  echo "==> $*"
}

need() {
  if ! command -v "$1" >/dev/null 2>&1; then
    echo "missing tool: $1" >&2
    exit 1
  fi
}

# fetch NAME REPO TAG [submodules]: a shallow clone of one tag, kept between runs. When
# versions.env names another tag, the old sources and their build go, so a local build
# never mixes versions.
fetch() {
  local name=$1 repo=$2 tag=$3 submodules=${4:-}
  if [ -d "$SRC/$name/.git" ]; then
    if [ "$(cat "$SRC/$name.tag" 2>/dev/null)" = "$tag" ]; then
      return
    fi
    step "$name changed to $tag: fetching again"
    rm -rf "$SRC/$name" "$WORK/build-$name" "$WORK/stamp-$name" "$WORK/stamp-mpv"
  fi
  step "fetch $name $tag"
  # Line endings exactly as upstream: Git for Windows would turn them into CRLF, and the
  # patches (and some build scripts) expect LF.
  if [ -n "$submodules" ]; then
    git -c core.autocrlf=false clone --depth 1 --branch "$tag" \
      --recurse-submodules --shallow-submodules "$repo" "$SRC/$name"
  else
    git -c core.autocrlf=false clone --depth 1 --branch "$tag" "$repo" "$SRC/$name"
  fi
  echo "$tag" >"$SRC/$name.tag"
}

# done_before NAME: true when NAME was built and installed in an earlier run.
done_before() {
  [ -f "$WORK/stamp-$1" ]
}

mark_done() {
  touch "$WORK/stamp-$1"
}

# meson_build NAME [meson options...]: configure, build and install one meson project.
meson_build() {
  local name=$1
  shift
  if done_before "$name"; then
    return
  fi
  step "build $name"
  rm -rf "$WORK/build-$name"
  meson setup "$WORK/build-$name" "$SRC/$name" \
    --prefix="$PREFIX" --libdir=lib --buildtype=release --wrap-mode=nodownload "$@"
  meson compile -C "$WORK/build-$name"
  meson install -C "$WORK/build-$name"
  mark_done "$name"
}

# apply_patches PROJECT PLATFORM: applies packaging/libmpv/patches/PLATFORM/PROJECT-*.patch
# to its sources, once. A patch that neither applies nor is applied already stops the
# build (the sources changed under it). The applied patches ship with the build
# (licenses/patches), as the LGPL asks. Patches are applied whatever their line endings
# (a Windows checkout may turn them into CRLF).
apply_patches() {
  local project=$1 platform=$2
  mkdir -p "$WORK/applied-patches"
  for patch in "$ROOT"/packaging/libmpv/patches/"$platform"/"$project"-*.patch; do
    [ -e "$patch" ] || continue
    if ! git -C "$SRC/$project" apply --ignore-whitespace --reverse --check "$patch" 2>/dev/null; then
      step "patch $project: $(basename "$patch")"
      git -C "$SRC/$project" apply --ignore-whitespace "$patch"
    fi
    cp "$patch" "$WORK/applied-patches/"
  done
}

# check_lgpl: refuse to package anything built with GPL or non-free parts.
check_lgpl() {
  step "check that nothing is GPL"
  if ! grep -q "#define CONFIG_GPL 0" "$WORK/build-ffmpeg/config.h"; then
    echo "FFmpeg was configured with GPL parts" >&2
    exit 1
  fi
  if ! grep -q "#define CONFIG_NONFREE 0" "$WORK/build-ffmpeg/config.h"; then
    echo "FFmpeg was configured with non-free parts" >&2
    exit 1
  fi
  local gpl
  gpl=$(meson introspect "$WORK/build-mpv" --buildoptions |
    python3 -c 'import json, sys; print([o["value"] for o in json.load(sys.stdin) if o["name"] == "gpl"][0])')
  if [ "$gpl" != "False" ]; then
    echo "mpv was configured with gpl=$gpl" >&2
    exit 1
  fi
}

# copy_license OUT PROJECT FILE...: copies the first FILE that exists in the project's
# sources to OUT/licenses/PROJECT-FILE; fails when none does.
copy_license() {
  local out=$1 project=$2
  shift 2
  local found=
  for file in "$@"; do
    if [ -f "$SRC/$project/$file" ]; then
      cp "$SRC/$project/$file" "$out/licenses/$project-$(basename "$file")"
      found=yes
    fi
  done
  if [ -z "$found" ]; then
    echo "no license file found for $project (looked for: $*)" >&2
    exit 1
  fi
}

# licenses OUT: the licenses of mpv and FFmpeg, and the notice of this project.
licenses() {
  local out=$1
  mkdir -p "$out/licenses"
  copy_license "$out" mpv LICENSE.LGPL Copyright
  copy_license "$out" ffmpeg COPYING.LGPLv2.1 LICENSE.md
  cp "$ROOT/THIRD-PARTY-NOTICES.md" "$out/licenses/"
  if [ -n "$(ls -A "$WORK/applied-patches" 2>/dev/null)" ]; then
    mkdir -p "$out/licenses/patches"
    cp "$WORK"/applied-patches/* "$out/licenses/patches/"
  fi
}

# build_info OUT: what was built from what, for the notices and for debugging.
build_info() {
  local out=$1
  {
    echo "libmpv for Duckly, $LIBMPV_RELEASE, built $(date -u +%Y-%m-%d) on $(uname -sm)"
    echo "Built under the LGPL: mpv -Dgpl=false; FFmpeg without --enable-gpl/--enable-nonfree."
    echo "Build scripts: scripts/libmpv/ in the Duckly app repository."
    echo
    echo "mpv        $MPV_REPO $MPV_TAG"
    echo "FFmpeg     $FFMPEG_REPO $FFMPEG_TAG"
    for project in libplacebo libass freetype harfbuzz fribidi dav1d; do
      if [ -d "$SRC/$project/.git" ]; then
        echo "$project $(git -C "$SRC/$project" describe --tags --always)"
      fi
    done
  } >"$out/BUILD-INFO.txt"
}

# package OUT NAME: OUT as target/libmpv/NAME.tar.gz with its sha256 next to it.
package() {
  local out=$1 name=$2
  local dist=$ROOT/target/libmpv
  mkdir -p "$dist"
  tar -C "$out" -czf "$dist/$name.tar.gz" .
  (cd "$dist" && {
    if command -v shasum >/dev/null 2>&1; then
      shasum -a 256 "$name.tar.gz"
    else
      sha256sum "$name.tar.gz"
    fi
  } >"$name.tar.gz.sha256")
  step "done: $dist/$name.tar.gz"
}

JOBS=$( (command -v nproc >/dev/null && nproc) || sysctl -n hw.ncpu 2>/dev/null || echo 4)
