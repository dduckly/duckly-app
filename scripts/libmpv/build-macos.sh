#!/usr/bin/env bash
# Builds libmpv for the built-in player on macOS (Apple silicon), under the LGPL
# (decision 013). Output: target/libmpv/libmpv-macos-arm64.tar.gz with
#   libmpv.2.dylib    one library: FFmpeg, libplacebo, libass and their dependencies are
#                     linked in, so it needs nothing but macOS itself
#   licenses/         the licenses of everything inside, and THIRD-PARTY-NOTICES.md
#   BUILD-INFO.txt    what it was built from
#
# Needs: Xcode command line tools, and `brew install meson ninja nasm pkg-config autoconf
# automake libtool`. Takes a while the first time; later runs reuse target/libmpv-build.
# The libmpv workflow (.github/workflows/libmpv.yml) runs this on GitHub.
source "$(dirname "$0")/common.sh"

for tool in git meson ninja pkg-config autoreconf make python3 install_name_tool otool codesign; do
  need "$tool"
done

export MACOSX_DEPLOYMENT_TARGET=$MACOS_MIN
# Only what is built here; never Homebrew's libraries.
export PKG_CONFIG_LIBDIR=$PREFIX/lib/pkgconfig
export PKG_CONFIG_PATH=$PKG_CONFIG_LIBDIR
export CFLAGS="-mmacosx-version-min=$MACOS_MIN -I$PREFIX/include"
export CXXFLAGS=$CFLAGS
export LDFLAGS="-mmacosx-version-min=$MACOS_MIN -L$PREFIX/lib"
# Homebrew installs GNU libtoolize as glibtoolize (macOS has its own libtool).
if command -v glibtoolize >/dev/null 2>&1; then
  export LIBTOOLIZE=glibtoolize
fi

fetch dav1d "$DAV1D_REPO" "$DAV1D_TAG"
fetch zimg "$ZIMG_REPO" "$ZIMG_TAG"
fetch freetype "$FREETYPE_REPO" "$FREETYPE_TAG"
fetch fribidi "$FRIBIDI_REPO" "$FRIBIDI_TAG"
fetch harfbuzz "$HARFBUZZ_REPO" "$HARFBUZZ_TAG"
fetch libass "$LIBASS_REPO" "$LIBASS_TAG"
fetch libplacebo "$LIBPLACEBO_REPO" "$LIBPLACEBO_TAG" submodules
fetch ffmpeg "$FFMPEG_REPO" "$FFMPEG_TAG"
fetch mpv "$MPV_REPO" "$MPV_TAG"

# Every dependency as a static library, linked into libmpv at the end.
meson_build dav1d --default-library=static -Denable_tools=false -Denable_tests=false
meson_build freetype --default-library=static \
  -Dharfbuzz=disabled -Dpng=disabled -Dbzip2=disabled -Dbrotli=disabled -Dzlib=disabled
meson_build fribidi --default-library=static -Ddocs=false -Dbin=false -Dtests=false
meson_build harfbuzz --default-library=static --auto-features=disabled -Dfreetype=enabled
meson_build libplacebo --default-library=static --auto-features=disabled \
  -Ddemos=false -Dtests=false

# The software renderer converts HDR (BT.2020, PQ) to the BT.709 picture the app draws
# through zimg; with swscale alone HDR looked pale.
if ! done_before zimg; then
  step "build zimg"
  (
    cd "$SRC/zimg"
    ./autogen.sh
    ./configure --prefix="$PREFIX" --disable-shared --enable-static --disable-testapp \
      --disable-example --disable-unit-test
    make -j"$JOBS"
    make install
  )
  mark_done zimg
fi

if ! done_before libass; then
  step "build libass"
  (
    cd "$SRC/libass"
    ./autogen.sh
    ./configure --prefix="$PREFIX" --disable-shared --enable-static \
      --disable-fontconfig --disable-require-system-font-provider --disable-libunibreak
    make -j"$JOBS"
    make install
  )
  mark_done libass
fi

if ! done_before ffmpeg; then
  step "build FFmpeg (LGPL)"
  rm -rf "$WORK/build-ffmpeg"
  mkdir -p "$WORK/build-ffmpeg"
  (
    cd "$WORK/build-ffmpeg"
    # Nothing is found by chance (--disable-autodetect); what is needed is named.
    "$SRC/ffmpeg/configure" --prefix="$PREFIX" \
      --enable-static --disable-shared --enable-pic \
      --disable-programs --disable-doc --disable-debug \
      --disable-indevs --disable-outdevs \
      --disable-autodetect \
      --enable-videotoolbox --enable-audiotoolbox --enable-securetransport \
      --enable-zlib --enable-iconv --enable-libdav1d \
      --pkg-config-flags=--static \
      --extra-cflags="$CFLAGS" --extra-ldflags="$LDFLAGS"
    make -j"$JOBS"
    make install
  )
  mark_done ffmpeg
fi

if ! done_before mpv; then
  step "build libmpv (LGPL)"
  rm -rf "$WORK/build-mpv"
  apply_patches mpv macos
  # Our libraries exist only as static ones, so their own dependencies must be named too:
  # pkg-config answers with --static. (Meson's prefer_static would do that, but it also
  # asks for a static iconv, which macOS does not have.)
  wrapper=$WORK/pkg-config-static
  printf '#!/bin/sh\nexec pkg-config --static "$@"\n' >"$wrapper"
  chmod 755 "$wrapper"
  # harfbuzz and libplacebo hold C++; libmpv is linked as C, so the C++ runtime is named.
  PKG_CONFIG=$wrapper LDFLAGS="$LDFLAGS -lc++" meson setup "$WORK/build-mpv" "$SRC/mpv" \
    --prefix="$PREFIX" --libdir=lib --buildtype=release --wrap-mode=nodownload \
    --default-library=shared --auto-features=disabled \
    -Dgpl=false -Dlibmpv=true -Dcplayer=false \
    -Dcoreaudio=enabled -Diconv=enabled -Dzlib=enabled -Dzimg=enabled \
    -Dgl=enabled -Dplain-gl=enabled
  meson compile -C "$WORK/build-mpv"
  meson install -C "$WORK/build-mpv"
  mark_done mpv
fi

check_lgpl

OUT=$WORK/out-macos-arm64
rm -rf "$OUT"
mkdir -p "$OUT"
step "collect"
cp "$PREFIX/lib/libmpv.2.dylib" "$OUT/libmpv.2.dylib"
chmod 755 "$OUT/libmpv.2.dylib"
install_name_tool -id "@rpath/libmpv.2.dylib" "$OUT/libmpv.2.dylib"
# Everything but macOS's own libraries must be inside.
otool -L "$OUT/libmpv.2.dylib"
if otool -L "$OUT/libmpv.2.dylib" | tail -n +2 |
  grep -v -E '^[[:space:]]+(/System/Library/|/usr/lib/|@rpath/libmpv)'; then
  echo "libmpv links a library that is not part of macOS (above)" >&2
  exit 1
fi
codesign --force --sign - "$OUT/libmpv.2.dylib"
# mpv links with undefined symbols allowed, so a missing one shows only when the library is
# loaded: load it now, resolving everything, as the app will.
python3 -c 'import ctypes, os, sys; ctypes.CDLL(sys.argv[1], mode=os.RTLD_NOW)' \
  "$OUT/libmpv.2.dylib"

licenses "$OUT"
copy_license "$OUT" libplacebo LICENSE
copy_license "$OUT" libass COPYING
copy_license "$OUT" freetype LICENSE.TXT docs/FTL.TXT
copy_license "$OUT" harfbuzz COPYING
copy_license "$OUT" fribidi COPYING
copy_license "$OUT" dav1d COPYING
copy_license "$OUT" zimg COPYING
build_info "$OUT"
package "$OUT" libmpv-macos-arm64
