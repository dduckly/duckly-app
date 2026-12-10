# 014: The app icon (macOS bundle, Windows resource)

- **Status:** accepted
- **Context:** The app showed the generic icon on both platforms. The icon is one
  1024 × 1024 PNG, `packaging/icon/duckly.png`.
- **Decision:**
  1. **macOS:** `scripts/bundle-macos.sh` turns the PNG into `Duckly.icns` with the
     system's `sips` and `iconutil` and names it (`CFBundleIconFile`) in `Info.plist`.
     No new dependency.
  2. **Windows:** the icon must live inside the `.exe` as a resource. A new build
     dependency, **`winresource`** (MIT, a maintained fork of `winres`), compiles
     `packaging/icon/duckly.ico` into it from `build.rs`, with the Windows SDK's `rc.exe`
     on the MSVC release builds. It is added to the dependency allowlist (spec section
     4); it runs only at build time and does nothing for other targets.
  3. **The `.ico`** (16 to 256 px) is made from the PNG and committed next to it, so the
     build needs no image tool.
- **Rejected:** a resource step in the release workflow (a downloaded tool such as
  `rcedit` patching the finished `.exe`): no new crate, but it would not cover local
  builds and adds an untrusted download to the release.
- **Consequences:** if no resource compiler is found (some cross builds from macOS with
  MinGW), the build goes on with a warning and the `.exe` has no icon. `Cargo.lock` gets
  `winresource` and its few dependencies; the release workflow builds with `--locked`, so
  the lock file is committed with this change.
