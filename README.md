# duckly-app

A native desktop app (GPUI) on top of the duckly engine in `../engine`. The source of
truth is `duckly-app.md` (project docs); choices it does not cover are in
[`docs/decisions/`](docs/decisions/README.md).

## Run

```bash
cargo run              # real engine, data in the platform app-support folder
cargo run -- --demo    # invented data, every screen state, no network
./scripts/ci.sh        # fmt, clippy -D warnings, tests, docs
./scripts/build-windows.sh   # cross-build for Windows (needs rustup + mingw-w64)
```

Needs `rustup` (the toolchain is pinned in `rust-toolchain.toml`). On macOS the Metal
shader compiler comes with Xcode (`xcodebuild -downloadComponent MetalToolchain` if
`xcrun -f metal` finds nothing).

The app starts empty and suggests no addons. Add an addon by its manifest URL on the
Addons screen; nothing is installed until you confirm the preview.

## Shortcuts

| macOS | Windows / Linux | |
|---|---|---|
| ⌘K, ⌘F | Ctrl+K, Ctrl+F | Search |
| Esc, ⌘[, mouse back button | Esc, Alt+←, mouse back button | Back |
| ⌘R | Ctrl+R, F5 | Reload the screen |
| ⌘Q | Ctrl+Q | Quit |

## Layout

```
src/
├─ main.rs            tokio bridge + GPUI application + window (wiring only)
├─ root.rs            top bar, navigation stack, detail + streams panel, executes Actions, toasts
├─ action.rs          what a screen asks the root to do (Command pattern)
├─ navigator.rs       routes and the back stack (pure)
├─ outcomes.rs        per-addon status text: empty ≠ failed ≠ skipped (pure)
├─ toasts.rs          engine notices → toasts, toast queue (pure)
├─ keys.rs            shortcuts
├─ settings.rs        the app's own settings and their file format (pure)
├─ bridge/            the ONLY module that touches the engine, tokio and processes
│  ├─ mod.rs          runtime, ViewFeed (watch channel, RAII cancel), commands, events
│  └─ player.rs       IINA / mpv / system default; pure argument builder + launcher
├─ screens/<name>/    model.rs (pure: apply(view), update(msg) -> Action) + view.rs (GPUI)
│  home, search, detail, streams (the panel on a detail), addons;
│  library (continue watching), downloads, settings
├─ widgets/           buttons and pills, posters, layout, status list, notice, icon, text input
├─ assets.rs          bundled SVG icons and fonts (Instrument Sans, JetBrains Mono; SIL OFL)
└─ demo.rs            synthetic views for --demo
tests/layering.rs     dependency and security rules from the spec, checked on the sources
```

Data flows one way: engine view → `bridge` feed → `root` → `screen.apply` → render;
user input → `model.update` → `Action` → `root` → bridge command. Closing a screen drops
its feed, which cancels its engine query.
