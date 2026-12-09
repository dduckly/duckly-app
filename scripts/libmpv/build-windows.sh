#!/usr/bin/env bash
# Builds libmpv for the built-in player on Windows, under the LGPL (decision 013). Runs in
# an MSYS2 shell: UCRT64 for x64, CLANGARM64 for arm64. Output:
# target/libmpv/libmpv-windows-<arch>.tar.gz with
#   libmpv-2.dll      mpv (built here, LGPL)
#   av*.dll, sw*.dll  FFmpeg (built here, LGPL)
#   *.dll             the MSYS2 libraries they use (libass, libplacebo, freetype, …), all
#                     under licenses that allow this (checked below)
#   licenses/         their licenses and THIRD-PARTY-NOTICES.md
#   BUILD-INFO.txt    what it was built from
#
# Needs the MSYS2 packages the libmpv workflow installs (.github/workflows/libmpv.yml).
source "$(dirname "$0")/common.sh"

for tool in git meson ninja pkg-config make python3 ldd; do
  need "$tool"
done
if [ -z "${MINGW_PREFIX:-}" ]; then
  echo "run this in an MSYS2 UCRT64 or CLANGARM64 shell" >&2
  exit 1
fi

case "${MSYSTEM:-}" in
  UCRT64) ARCH=x64 ;;
  CLANGARM64) ARCH=arm64 ;;
  *)
    echo "unsupported MSYS2 environment: ${MSYSTEM:-none}" >&2
    exit 1
    ;;
esac

# Our FFmpeg first, then MSYS2's libraries.
export PKG_CONFIG_PATH="$PREFIX/lib/pkgconfig:$MINGW_PREFIX/lib/pkgconfig"

fetch ffmpeg "$FFMPEG_REPO" "$FFMPEG_TAG"
fetch mpv "$MPV_REPO" "$MPV_TAG"

if ! done_before ffmpeg; then
  step "build FFmpeg (LGPL)"
  rm -rf "$WORK/build-ffmpeg"
  mkdir -p "$WORK/build-ffmpeg"
  # MSYS2's own tools run as x64 even on an arm64 machine, so FFmpeg would guess x86 from
  # `uname -m` (and ask for nasm): the target is named.
  compiler=(--target-os=mingw32)
  if [ "$ARCH" = arm64 ]; then
    compiler+=(--arch=aarch64 --cc=clang --cxx=clang++)
  else
    compiler+=(--arch=x86_64)
  fi
  (
    cd "$WORK/build-ffmpeg"
    # Nothing is found by chance (--disable-autodetect); what is needed is named.
    "$SRC/ffmpeg/configure" --prefix="$PREFIX" "${compiler[@]}" \
      --enable-shared --disable-static \
      --disable-programs --disable-doc --disable-debug \
      --disable-indevs --disable-outdevs \
      --disable-autodetect \
      --enable-schannel --enable-d3d11va --enable-dxva2 \
      --enable-zlib --enable-libdav1d
    make -j"$JOBS"
    make install
  )
  mark_done ffmpeg
fi

if ! done_before mpv; then
  step "build libmpv (LGPL)"
  rm -rf "$WORK/build-mpv"
  apply_patches mpv windows
  meson setup "$WORK/build-mpv" "$SRC/mpv" \
    --prefix="$PREFIX" --libdir=lib --buildtype=release --wrap-mode=nodownload \
    --default-library=shared --auto-features=disabled \
    -Dgpl=false -Dlibmpv=true -Dcplayer=false \
    -Dwasapi=enabled -Dwin32-threads=enabled -Diconv=enabled -Dzlib=enabled -Dzimg=enabled \
    -Dgl=enabled -Dplain-gl=enabled
  meson compile -C "$WORK/build-mpv"
  meson install -C "$WORK/build-mpv"
  mark_done mpv
fi

check_lgpl

OUT=$WORK/out-windows-$ARCH
rm -rf "$OUT"
mkdir -p "$OUT"
step "collect"
cp "$PREFIX/bin/libmpv-2.dll" "$OUT/"
# Every DLL libmpv needs, through all levels: our FFmpeg, then MSYS2's libraries. Windows'
# own DLLs stay out. The import tables are read with objdump rather than asking ldd,
# which loads the DLLs: on Windows on ARM, MSYS2's ldd runs emulated and stops resolving
# at the first API-set DLL.
OBJDUMP=$(command -v objdump || command -v llvm-objdump || true)
if [ -z "$OBJDUMP" ]; then
  echo "neither objdump nor llvm-objdump is installed" >&2
  exit 1
fi
# find_dll NAME: the DLL called NAME (any case) in our prefix or MSYS2's, or nothing.
find_dll() {
  local dir found
  for dir in "$PREFIX/bin" "$MINGW_PREFIX/bin"; do
    found=$(find "$dir" -maxdepth 1 -iname "$1" -print -quit 2>/dev/null)
    if [ -n "$found" ]; then
      echo "$found"
      return
    fi
  done
}
queue=("$PREFIX/bin/libmpv-2.dll")
seen=" libmpv-2.dll "
: >"$WORK/dlls.txt"
while [ ${#queue[@]} -gt 0 ]; do
  current=${queue[0]}
  queue=("${queue[@]:1}")
  for name in $("$OBJDUMP" -p "$current" | awk '/DLL Name:/ { print $3 }' | tr -d '\r'); do
    lower=$(echo "$name" | tr '[:upper:]' '[:lower:]')
    case "$seen" in *" $lower "*) continue ;; esac
    seen="$seen$lower "
    path=$(find_dll "$name")
    if [ -n "$path" ]; then
      echo "$name => $path" | tee -a "$WORK/dlls.txt"
      queue+=("$path")
    fi
  done
done
ours=$(awk -v prefix="$PREFIX/bin/" 'index($3, prefix) == 1 { print $3 }' "$WORK/dlls.txt" | sort -u)
deps=$(awk -v prefix="$MINGW_PREFIX/bin/" 'index($3, prefix) == 1 { print $3 }' "$WORK/dlls.txt" | sort -u)
if [ -z "$ours" ]; then
  echo "libmpv does not import the FFmpeg DLLs built here" >&2
  exit 1
fi
for dll in $ours $deps; do
  cp "$dll" "$OUT/"
done

# Libraries under the GPL (or not free) must not come along. These are the usual ones
# around FFmpeg and mpv; none should be here, since our FFmpeg and mpv do not use them.
if ls "$OUT" | grep -i -E '^(libx264|libx265|libxvidcore|librubberband|libpostproc|libvidstab|libfdk|libmpv-1)'; then
  echo "a GPL or non-free library was pulled in (above)" >&2
  exit 1
fi

licenses "$OUT"
# MSYS2 installs each package's license under share/licenses/<package>.
for dll in $deps; do
  package=$(pacman -Qqo "$dll" 2>/dev/null || true)
  name=${package#"$MINGW_PACKAGE_PREFIX"-}
  if [ -n "$name" ] && [ -d "$MINGW_PREFIX/share/licenses/$name" ]; then
    mkdir -p "$OUT/licenses/$name"
    cp -r "$MINGW_PREFIX/share/licenses/$name/." "$OUT/licenses/$name/"
  fi
  echo "$(basename "$dll") ${package:-unknown package}" >>"$OUT/licenses/DLLS.txt"
done
build_info "$OUT"
package "$OUT" "libmpv-windows-$ARCH"
