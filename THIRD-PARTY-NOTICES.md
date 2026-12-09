# Third-party software in Duckly

Duckly is © 2026 Nikola Nedeljkovic (see `LICENSE`). Release builds of Duckly ship these
libraries with the app. They keep their own licenses, which the Duckly license does not
change.

## The built-in player: libmpv and FFmpeg (LGPL)

Duckly plays video in its own window with **libmpv** (mpv) and **FFmpeg**. Nikola
Nedeljkovic builds them for Duckly and distributes them under the **GNU Lesser General
Public License**. FFmpeg is unmodified. mpv carries one small build fix, shipped in
`licenses/patches` and kept in `packaging/libmpv/patches/<platform>` of the Duckly repository.

- **mpv** (https://mpv.io) is built with `-Dgpl=false`. This makes it available under the
  LGPL version 2.1 or later.
- **FFmpeg** (https://ffmpeg.org) is built without `--enable-gpl` and without
  `--enable-nonfree`. This makes it available under the LGPL version 2.1 or later.

The license texts are in the `licenses` folder next to the libraries:

- **macOS:** `Duckly.app/Contents/Resources/licenses`
- **Windows:** the `licenses` folder next to `duckly-app.exe`

What the builds contain:

- **Versions:** `BUILD-INFO.txt` lists the exact versions.
- **Build scripts:** `scripts/libmpv/` in the Duckly repository builds them from those
  sources.
- **Configuration:** `packaging/libmpv/versions.env` holds the source addresses and tags.

**Your rights under the LGPL:** you may replace these libraries with your own build of the
same libraries, and Duckly will use it. Duckly loads libmpv when it starts and does not
contain it. Replace these files:

- **macOS:** `Duckly.app/Contents/Frameworks/libmpv.2.dylib`
- **Windows:** `libmpv-2.dll` and the FFmpeg DLLs next to `duckly-app.exe`

Or set the `DUCKLY_LIBMPV` environment variable to the full path of another libmpv.

**Source code:** Nikola Nedeljkovic will provide the complete corresponding source code of
these libraries, as built for any Duckly release, on request, for at least three years after
that release. You can also get it from the upstream projects at the tags named in
`BUILD-INFO.txt`.

## Libraries libmpv uses

These are built from source on macOS and linked into `libmpv.2.dylib`. On Windows they come
from MSYS2 as separate DLLs; `licenses/DLLS.txt` lists each DLL and its MSYS2 package.

| Library | License |
|---|---|
| libplacebo | LGPL 2.1 or later |
| libass | ISC |
| FreeType | FreeType License (FTL) |
| HarfBuzz | MIT ("Old MIT") |
| FriBidi | LGPL 2.1 or later |
| dav1d | BSD 2-clause |
| zimg | WTFPL |

On Windows, the MSYS2 libraries these depend on (for example GLib, libiconv, zlib, libpng,
brotli, Expat, shaderc, glslang, SPIRV-Cross, Vulkan loader, lcms2) also come along. Their
licenses are copied from the MSYS2 packages into `licenses/<package>`. The build fails if a
GPL or non-free library would be included.

## Fonts

**Instrument Sans** and **JetBrains Mono** are under the SIL Open Font License 1.1
(`assets/fonts/OFL-*.txt`).

## Rust crates

The app is built from the duckly engine, GPUI and other Rust crates. Each keeps the license
it is published under (MIT, Apache-2.0 and similar). They are compiled into the program.
