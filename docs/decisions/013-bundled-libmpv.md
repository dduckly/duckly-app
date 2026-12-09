# 013: libmpv in the release, built by us under the LGPL

- **Status:** accepted, unverified (written without running the builds; the first runs of
  the libmpv workflow will show what still needs fixing).
- **Context:** The built-in player (decision 012) loads libmpv at run time. Until now each
  user had to install it (`brew install mpv`, or a DLL next to the exe). The developer wants
  the app to play without that. Common prebuilt libmpv builds (Homebrew's, the usual
  Windows ones) are GPL, and bundling them would bind the app to the GPL. The developer
  chose the LGPL.
- **Decision:**
  1. **We build libmpv ourselves, under the LGPL**, in a separate workflow
     (`.github/workflows/libmpv.yml`), only when its version changes.
     - **mpv:** `-Dgpl=false`.
     - **FFmpeg:** without `--enable-gpl` or `--enable-nonfree`, and with
       `--disable-autodetect`, so only what is named gets in.
     - **Check:** the build stops if FFmpeg's `config.h` or mpv's options say otherwise
       (`check_lgpl`).
  2. **Pinned sources.** `packaging/libmpv/versions.env` pins the exact tags: mpv 0.42.0,
     FFmpeg 7.1.1, libplacebo, libass, FreeType, HarfBuzz, FriBidi and dav1d. It also names
     the release that holds the result (`LIBMPV_RELEASE`). A tag of that name builds all
     three platforms and publishes them as a GitHub release, with a `.sha256` per archive.
  3. **macOS arm64** (`scripts/libmpv/build-macos.sh`):
     - Every dependency is built from source as a static library and linked into one
       `libmpv.2.dylib`, which needs only macOS's own libraries (checked with `otool -L`).
     - Minimum macOS 11. TLS through SecureTransport, hardware decoding through
       VideoToolbox, audio through CoreAudio.
     - Signed ad hoc.
     - mpv is built without Cocoa (which would need Swift). mpv (0.40 to 0.42) then leaves out
       `osdep/utils-mac.c`, which its CoreAudio output needs. One small patch
       (`packaging/libmpv/patches/macos/`) adds that file back. The patch ships with the build,
       as the LGPL asks.
     - The script loads the finished library once (`ctypes`, resolving every symbol),
       because mpv links with undefined symbols allowed.
  4. **Windows x64 and arm64** (`scripts/libmpv/build-windows.sh`, in MSYS2 UCRT64 or
     CLANGARM64):
     - FFmpeg and mpv are built here, as DLLs.
     - libass, libplacebo, dav1d and the rest come from MSYS2 as DLLs, collected with
       `ldd`, with their licenses from the packages.
     - TLS through Schannel, hardware decoding through D3D11VA/DXVA2, audio through
       WASAPI.
     - The build stops if a known GPL or non-free DLL turns up.
  5. **Check in CI.** The workflow loads each fresh build through the `duckly-video` crate
     and starts a playback that must fail cleanly (`cargo test -- --ignored`, an ignored
     test that needs `DUCKLY_LIBMPV`). This proves the library loads, renders and reports.
  6. **App releases** (`release.yml`) download the build named in `versions.env`
     (`scripts/fetch-libmpv.sh`, checking its sha256) and put it where the app already
     looks:
     - **macOS:** `Duckly.app/Contents/Frameworks` (`scripts/bundle-macos.sh` with
       `LIBMPV_DIR`).
     - **Windows:** next to `duckly-app.exe` in the zip.

     The licenses go along: `licenses/`, `BUILD-INFO.txt`, `THIRD-PARTY-NOTICES.md` and
     `LICENSE`. An app release fails if that libmpv release does not exist yet.
  7. **The app's own license:** `LICENSE`, © 2026 Nikola Nedeljkovic, all rights reserved.
     The LGPL libraries keep their own terms (`THIRD-PARTY-NOTICES.md`), which the app
     meets because:
     - it loads them at run time, so a user can replace them;
     - it ships their license texts;
     - it names the exact sources;
     - it offers the source on request.

     Settings → About shows the copyright and points to the notices.
- **Rejected:**
  - **Homebrew's dylibs:** GPL, dozens of files, and built for the runner's newest macOS.
  - **Ready-made LGPL builds from other projects:** MPVKit (Swift/Xcode frameworks), and
    Windows `mpv-dev-lgpl` archives (no stable names to pin, x64 only).
  - **A Rust crate:** none on crates.io ships or builds libmpv; `libmpv-sys` and
    `libmpv2-sys` are only bindings.
- **Consequences:**
  - **Order of a first release with the player inside:**
    1. Push the tag `libmpv-0.42.0-2`.
    2. Wait for the libmpv release.
    3. Tag the app.
  - **Size:** the app archive grows by roughly 30–60 MB (Windows more, because of the
    separate DLLs).
  - **Cost of a libmpv update:** change the tags and `LIBMPV_RELEASE`, push the new tag.
    The first build of a version takes long (FFmpeg); runs of the same version reuse
    `actions/cache`.
  - **Not done:**
    - Apple notarization and a Developer ID signature (an unsigned app needs right-click →
      Open once).
    - Intel macOS.
    - Linux.
    - A local Windows cross-build with libmpv: `build-windows.sh` copies one in when
      `LIBMPV_DIR` is set.

## Update (2026-12-09): mpv 0.42.0

mpv 0.40 played without sound on macOS and crashed when the default output changed
(AirPods connecting). Its CoreAudio output handed the audio unit a channel *layout* as its
channel *map* (the system logged an input channel of 6619138, which is the stereo layout
tag), and when that output failed to start it kept a device listener pointing at freed
memory, which crashed in `mp_msg_va` on the next device change. mpv 0.42.0 fixes both
("remove misusage of audio unit channel map API", "register hotplug after successful
audiounit init", "cleanup ao on init failure", and a reload on device change). The pins
move to mpv 0.42.0 and libplacebo 7.387.0, which it requires; the macOS patch still
applies unchanged.

## Update (2026-12-09): zimg for HDR colours

The app draws frames that mpv converts to 8-bit BGR on the CPU (`sw` render API). With
swscale alone that conversion changes only the pixel format: HDR video (BT.2020 primaries,
PQ) was shown as if it were BT.709, pale and short of blue and green. libmpv is now built
with zimg (WTFPL), which mpv's software scaler uses when present and which converts
primaries and transfer to the BT.709/sRGB picture. Highlights above SDR white are clipped,
not tone-mapped; real tone mapping needs GPU rendering through libplacebo, a larger change
left for later. Dolby Vision profile 5 (no HDR10 base layer) still shows wrong colours.
Release libmpv-0.42.0-2.

## Update (2026-12-09): mpv's GPU renderer on macOS

The macOS build enables mpv's OpenGL render API (`-Dgl=enabled -Dplain-gl=enabled`).
The video crate makes an offscreen OpenGL 3.2 context of its own on the render thread,
mpv draws each frame into its framebuffer with the full GPU renderer (HDR tone mapping,
better scaling, 10-bit frames from the hardware decoder), and the pixels are read back to
the app as before. When OpenGL cannot be used the player falls back to the software
renderer (with zimg); `DUCKLY_SOFTWARE_VIDEO=1` forces it, for comparison. The log names
the renderer in use. Zero-copy display is not possible with GPUI 1.26 (its macOS surfaces
take only NV12 pixel buffers; its Windows renderer draws no surfaces). Windows keeps the
software renderer for now; mpv's D3D11 render API is the way there. Release
libmpv-0.42.0-3.

## Update (2026-12-09): the GPU renderer on Windows too

The Windows build enables the same OpenGL render API. The video crate makes its context
with WGL on a hidden 1 × 1 window of the render thread and reads frames back the same way
as on macOS, so both platforms share one render path. OpenGL rather than D3D11: the
read-back code, the framebuffer handling and mpv's settings stay the same, and every
Windows GPU driver ships OpenGL. Machines whose driver has only Windows' OpenGL 1.1
(virtual machines, remote desktop) fail at context or framebuffer setup and fall back to
the software renderer, as before. Hardware decoding still works (D3D11VA, with a copy
back to memory, because the plain GL context has no D3D interop). Release
libmpv-0.42.0-4.
