# Patches to the libmpv sources

Applied by `scripts/libmpv/*.sh` before building, and shipped with every build in
`licenses/patches`, so the modified sources can be rebuilt (LGPL).

- `mpv-coreaudio-without-cocoa.patch`: mpv 0.40 compiles `osdep/utils-mac.c` only with
  Cocoa (which needs Swift), but its CoreAudio output calls `cfstr_from_cstr` from it. Built
  without Cocoa, libmpv loaded with that symbol missing. The patch compiles the file
  whenever a macOS audio output is built.
