# 007: The Duckly design (`Duckly Screens`) in the app

- **Status:** accepted
- **Context:** A Claude Design handoff (`Duckly Screens.dc.html`, `TopBar.dc.html`) set the look: a warm dark palette with one amber accent, Instrument Sans with JetBrains Mono, a top bar instead of a sidebar, poster grids, a detail with its streams beside it, and eight screens. Some of it needs data or features the engine and the spec do not have.
- **Decisions:**
  1. **Theme and fonts.** `theme.rs` holds the design's OKLCH colors converted to sRGB once. Instrument Sans (400, 500, 600, 700) and JetBrains Mono (400, 500) are bundled in `assets/fonts` with their SIL OFL licenses and registered at start; if the platform refuses them GPUI falls back to its own font.
  2. **Top bar.** Logo, Home / Library / Addons, the search field in the middle (with the shortcut, now also ⌘K / Ctrl K) and Settings on the right. The field belongs to the search screen; clicking it or typing opens Search. On macOS the traffic lights sit at the bar's left end.
  3. **Grids, not sideways rows.** A home row is one line of the poster grid (8 columns at 1440 px, 4 to 10 with the window); "See all" opens it downwards and "Show more" goes on. Nothing scrolls sideways, which also ends the trackpad problems of horizontal rows.
  4. **Search** shows "Results for …", kind pills and the results grouped by addon and kind, as the design does. The engine does not say which catalog a result came from, so a group is addon plus kind.
  5. **Streams beside the details.** `Route::Streams` is gone. A detail shows a 540 px streams panel: a movie asks for its streams as soon as its details are in, a series when an episode is picked. Streams are grouped by addon in rank order, with quality pills; the engine's best match is highlighted.
  6. **Addons** are cards in a grid of three. There is no "Discover" tab and no Official / Community badge: the spec forbids suggested addons, and the engine has no such data. The filter pills are All / On / Off.
  7. **Library and Settings are layouts only.** The engine keeps no library or progress, and the app writes nothing to disk (spec 10). Library shows its tabs with empty lists that say so; Settings shows the preferences switched off with a "preview" note. Shortcuts and About in Settings are real.
  8. **Left out:** the embedded player (spec non-goal; streams open in IINA, mpv or the system player), "Continue watching", trailers and "Configure first".
- **Consequences:** When the engine gains a library, progress or settings, the Library and Settings screens get a model and a feed like the others; their layout is already in place.
