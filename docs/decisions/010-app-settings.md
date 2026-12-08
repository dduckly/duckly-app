# 010: The app's own settings

- **Status:** accepted (follows the preferences split, engine decision 045)
- **Context:** Settings are split: what changes the engine's work for a user (preferred quality, subtitle and audio languages) belongs to the engine; what is about presentation or this device belongs to the app.
- **Decision:**
  - `src/settings.rs` (pure) holds `AppSettings`: start screen, player (Automatic / IINA / mpv / System), subtitle size (mpv `--sub-scale`), show unsupported streams, ask before opening external links.
  - The bridge keeps them in `app-settings.conf` in the app data folder, next to `data.db` (written to a temporary file, then renamed). One `key = value` per line; unknown keys and bad values are ignored, a missing file gives the defaults. No JSON crate is added for five flat values (spec section 4). Without a data folder they live in memory.
  - A picked player that is not installed falls back to the automatic choice, and the play message says so.
  - With "ask before opening external links", a stream that turns out to be a web page shows a question in the streams panel; only "Open in browser" opens it.
  - The engine's preferences (decision 045 in the engine) are read from its `Preferences` view and written whole with `SetPreferences`, never stored by the app: preferred quality, audio language, subtitle language and fallback. `screens/settings/model.rs` builds the new value for each edit (pure, tested); the language lists are the engine's known codes. Without an engine they are switched off. Theme and interface language have a single option for now; autoplay of the next episode is not built yet.
- **Consequences:** Spec 10 ("the app writes nothing to disk except the engine's data") becomes "nothing outside the app data folder".
