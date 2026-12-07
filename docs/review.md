# App review against `duckly-app.md` (step A6.3)

State at the end of the roadmap. ✅ done · ⚠️ done with a note · ⛔ blocked · ➖ out of scope.

> Code was written without a local compiler and checked by `./scripts/ci.sh` on the
> developer's machine; the compiler is the source of truth.

## Roadmap (section 9)

| Step | Status | Where |
|---|---|---|
| A0.0 engine moved to `engine/` | ✅ | separate git repos `app/` and `engine/` (spec D2 says one repo; your choice, still works through `../engine`) |
| A0.1 engine image fetch | ⛔ | engine work, not done; blocks A3.2 |
| A1.1 workspace, lints, CI, layering test | ✅ | `Cargo.toml`, `scripts/ci.sh`, `tests/layering.rs`, decision 001 |
| A1.2 window and root view | ✅ | `main.rs`, `root.rs` |
| A1.3 bridge: runtime, engine start, `run()` | ✅ | `bridge/mod.rs`, decision 003 (start fails → red banner) |
| A2.1 routes, navigator, sidebar, Back | ✅ | `navigator.rs` |
| A2.2 addons list | ✅ | `screens/addons` |
| A2.3 install with preview + confirm, remove, enable | ✅ | preview dialog, remove asks first |
| A2.4 refresh, scopes, hash, toasts | ✅ | Settings panel per addon, `toasts.rs` |
| A3.1 home rows | ✅ | `screens/home` |
| A3.2 posters | ⛔ | placeholder tiles until the engine fetches images (A0.1); `img()` never used |
| A3.3 "More" per row | ✅ | reveal loaded titles, then `LoadMore` |
| A4.1 search with debounce and per-addon status | ✅ | `screens/search` |
| A4.2 detail for movies | ✅ | year, runtime, rating, genres, description, Streams |
| A4.3 seasons and episodes | ✅ | Specials last, episodes open their streams |
| A5.1 streams, unsupported, "Why?" | ✅ | `screens/streams`, `Explainer` in the bridge |
| A5.2 player launcher | ✅ | `bridge/player.rs`, decision 004 |
| A5.3 play flow, external links | ✅ | `Root::play` |
| A6.1 shortcuts | ✅ | `keys.rs` |
| A6.2 empty / loading / error states | ✅ | see below |
| A6.3 this review | ✅ | |

## Screens (section 5)

- **5.1 Addons** ✅ name, version, health, `local`, scopes, hash; on/off, remove (asks first); install URL + local checkbox → preview (name, domain, resources, types, warnings, blocking errors) → Confirm/Cancel; Refresh; first run opens here, explains, suggests nothing. Extra: the engine's overlap hints.
- **5.2 Home** ✅ one row per shelf, `"<name> · <type>"`, title and `year_text` as sent, failed rows name the addon, other rows unaffected, "More". ⚠️ 24 posters per row at first (performance); more on click.
- **5.3 Search** ✅ 300 ms debounce by timer message, new text replaces the subscription, progressive results, status per addon.
- **5.4 Detail** ✅ ⚠️ poster and background are placeholders (A3.2).
- **5.5 Streams** ✅ title, attributes, addon (+N), size, score reasons; "Show N unsupported" with the reason; "Why?"; Play.

## States (A6.2, section 3.4)

| Screen | Loading | Empty | Failed |
|---|---|---|---|
| Home | "Loading your feeds…" until the first snapshot | points to Addons | per row, with addon name |
| Addons | "Loading your addons…" | first-run text | install errors inline; command errors as toasts |
| Search | "Searching…" | "Nothing found for …" | per-addon status lines |
| Detail | "Loading…" + addon list | hint when no addon offers details | message + addon list |
| Streams | "Asking your addons…" | "No playable streams." | per-addon status; play errors inline |
| Engine down | red banner, app keeps running | | |

## Rules (sections 4, 6, 7, 10), each enforced by a test in `tests/layering.rs`

- ✅ only the `duckly` facade from the engine; only allowlisted crates
- ✅ models and pure modules import neither GPUI nor I/O; views and widgets no I/O
- ✅ tokio only in `bridge/`; processes only in `bridge/player.rs`, never a shell
- ✅ no `unwrap`/`expect`/`panic!` outside tests; `forbid(unsafe_code)`; no `println!` (clippy)
- ✅ no `img()`; no built-in addon or content URL (demo uses `.invalid` only)
- ✅ player and browser get http/https only, URL as one argument (unit tests in `bridge/player.rs`)
- ✅ install only through preview + confirm (model tests)
- ✅ URLs are never logged; the app writes only the engine's data folder

## Testing (section 8)

- ✅ models: home, search, detail, streams, addons; navigator; outcomes; toasts; text buffer
- ✅ bridge: in-memory engine gives an empty addons list and home; a bad URL gives an error
- ✅ player: argument builder, order, headers, scheme check
- ⚠️ "pop drops the route's handle, tested with a drop counter": the navigator is pure and
  holds no handles here; the root's slots own the feeds, and dropping a slot drops its GPUI
  task → feed → forwarder → engine `Subscription`. Testing that needs GPUI's test context
  (allowed later by section 8).

## After the roadmap: performance and UX

- **Rendering:** screens are `AnyView::cached` (rebuilt only when they notify);
  models report whether anything visible changed; dev builds optimize dependencies.
- **Lazy:** home draws 6 rows, then 6 more near the bottom; a row reveals or fetches
  its next titles near its right end (the end tile stays as a fallback, one request per
  page); search draws results a page at a time while scrolling; long seasons draw 40
  episodes at a time.
- **Loaders:** pulsing skeletons (home rows, search grid, detail hero, streams and addon
  rows) and spinners on waiting buttons, the "More" tile and busy summaries.
- **Recovery:** "Try again" on failed details and home rows, "Refresh" on streams,
  ⌘R reloads any screen, the mouse back button goes back.
- **Input:** word moves and deletes, ⌘⌫, ⌘←/→, a × to clear; recent searches (memory
  only); `stremio://` install links accepted.
- **Playing:** "Best match" badge and "Play best"; mpv gets the title, known subtitles
  and the resume position.
- **Addons:** priority (Move up / Move down), overlap hints.

## Open

1. **Compile and run `./scripts/ci.sh`** (see the note at the top).
2. **Engine A0.1** `fetch_image` in the facade, then A3.2 posters in the app.
3. Windows build unverified (decision 005).
4. "Later" items from section 5: subtitles picker, continue watching (needs player
   progress, decision 004), settings (player, data folder), full keyboard navigation,
   diagnostics panel.
