# App icon

Put the app icon here as `duckly.png`: one square PNG, 1024 × 1024 pixels, with
transparent corners (macOS draws no mask of its own; the usual shape is a rounded square
with about 10 % margin).

- **macOS:** `scripts/bundle-macos.sh` turns it into `Duckly.icns` (with `sips` and
  `iconutil`) and names it in `Info.plist`. The release workflow uses that script, so a
  release has the icon as soon as this file is committed.
- **Windows:** `duckly.ico` (16 to 256 px, made from the PNG) is compiled into the
  `.exe` by `build.rs` with `winresource` (decision 014). After changing the PNG, make
  the `.ico` again, e.g. `magick duckly.png -define icon:auto-resize=256,128,64,48,32,24,16 duckly.ico`.
