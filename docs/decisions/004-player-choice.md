# 004: Which player gets a stream

- **Status:** accepted. Since decision 012 the built-in player comes first when libmpv is installed; this order applies to the external players.
- **Context:** Spec section 7 and decision D5: IINA, then mpv, then the system default; never a shell; only http/https; warn instead of dropping request headers silently.
- **Decision:**
  1. Order IINA → mpv → system default, as D5 says, **except** when the stream asks for request headers and mpv is installed: then mpv goes first, because it is the only one of the three that can send them (`--http-header-fields-append=Name: value`, one argument per header, then `--`, then the URL). Otherwise the chosen player gets the URL and the screen shows a warning that the headers could not be sent.
  2. IINA is found in `/Applications` or `~/Applications`; mpv on `PATH` plus `/opt/homebrew/bin`, `/usr/local/bin` and `mpv.app`, because GUI apps on macOS get a short `PATH`.
  3. System default: `open` (macOS), `explorer` (Windows), `xdg-open` (Linux). `Playback::External` uses the same, after the same scheme check.
  4. The child process is reaped on a background thread; its output is discarded. The URL is never logged.
  5. mpv also gets the title (`--force-media-title`), the subtitles the engine already knows (`--sub-files-append`, http/https only) and the resume position (`--start=+<seconds>`). IINA (through `open -a`) and the system default get the address only.
  6. No progress reporting: an external player tells the app nothing (spec 7). Continue watching needs an embedded player or a player IPC integration, both out of scope.
- **Consequences:** `bridge/player.rs` holds a pure part (`choose`, `plan`, `check_scheme`, tested) and a small impure part (`detect`, `start`, `run`).
