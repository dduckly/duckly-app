# 002: UI shell choices before the bridge exists

- **Status:** accepted
- **Context:** The roadmap builds the bridge (A1.3) and the engine-backed screens (A2, A3) before any picture can show real data. The visual design is worth settling first.
- **Decisions:**
  1. **`--demo` flag.** `cargo run -- --demo` feeds the screens synthetic `duckly::protocol` views from `src/demo.rs` (invented titles, no real catalogs, no network). Without the flag the app starts empty on the Addons screen, as the spec requires. Since decision 003 the real engine feeds the screens without the flag. `demo.rs` stays as a design playground: it shows every state (failed, empty and loading rows, series, streams with an unsupported one) without installing anything. Its only address uses the reserved `.invalid` domain; a test keeps it that way. Installing, playing and engine commands answer "not available in demo mode".
  2. **Placeholder posters.** Posters are gradient tiles with initials, derived from the title. Real posters need the engine's image fetch (A0.1, A3.2); GPUI's `img()` with a URL is never used (spec section 6).
  3. **Own SVG icons, compiled in.** `assets/icons/*.svg` (drawn for this app, stroke-only, 24×24) are embedded with `include_bytes!` and served by `src/assets.rs`. Unicode glyphs came from different fallback fonts and did not line up.
  4. **Own one-line text input.** `widgets/text_input.rs` over a pure `widgets/text_buffer.rs`: typing, paste, arrows, Home/End, Backspace/Delete, Enter, Esc. No selection and no IME composition yet; enough for URLs and search.
- **Consequences:** Pure models (`screens/*/model.rs`) already consume the real engine view types, so swapping demo data for the bridge changes the feeder, not the screens.
