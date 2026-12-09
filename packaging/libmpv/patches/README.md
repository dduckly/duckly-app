# Patches to the libmpv sources

Applied by `scripts/libmpv/*.sh` before building, from the folder of the platform being
built (`macos/`, `windows/`). A build ships the patches it applied in `licenses/patches`, so
the modified sources can be rebuilt (LGPL). The Windows build needs none today.

- `macos/mpv-coreaudio-without-cocoa.patch`: mpv 0.40 to 0.42 compile `osdep/utils-mac.c` only with
  Cocoa (which needs Swift), but its CoreAudio output calls `cfstr_from_cstr` from it. Built
  without Cocoa, libmpv loaded with that symbol missing. The patch compiles the file
  whenever a macOS audio output is built.
