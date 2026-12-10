# App icon

Put the app icon here as `duckly.png`: one square PNG, 1024 × 1024 pixels, with
transparent corners (macOS draws no mask of its own; the usual shape is a rounded square
with about 10 % margin).

- **macOS:** `scripts/bundle-macos.sh` turns it into `Duckly.icns` (with `sips` and
  `iconutil`) and names it in `Info.plist`. The release workflow uses that script, so a
  release has the icon as soon as this file is committed.
- **Windows:** not wired yet. The icon has to be compiled into the `.exe` as a resource,
  which needs a decision (a build dependency such as `winresource`, or a resource step in
  the release workflow).
