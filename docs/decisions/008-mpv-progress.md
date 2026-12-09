# 008: Following mpv for Continue watching

- **Status:** accepted. The built-in player (decision 012) reports through the same `Tracker`, also on Windows.
- **Context:** The engine saves progress and serves a continue-watching list (engine decision 043), but only from `PlayerReport`s. The app hands streams to external players, so nobody reported anything.
- **Decision:**
  - When the chosen player is mpv, the app starts it with `--input-ipc-server=<socket>`. The socket path is fresh per run (`duckly-mpv-<pid>-<n>.sock` in the temporary folder). mpv creates it and removes it on exit; the app removes it too when the connection ends.
  - `bridge/mpv.rs` connects (retrying for up to 10 s while mpv starts), observes `time-pos`, `duration` and `pause`, and sends `PlayerReport::Position` every 5 s of movement (and on seeks), `Paused` with the position on pause, `Ended` at the end of the file, and the last position followed by `Stopped` when mpv quits early (engine decision 046: the playback ends and a torrent stops being served, without marking the video watched).
  - The few mpv messages read are flat JSON objects. A small, tested field reader handles them, so no JSON crate is added to the allowlist (spec section 4).
  - IINA and the system player are not followed. IINA is started through `open -a IINA`, which gives no control channel. On Windows mpv's control channel is a named pipe; it is not followed yet.
- **Consequences:** Continue watching fills when playing in mpv on macOS and Linux. The only thing the app puts outside the engine's data folder is that temporary socket, which mpv owns and removes; spec 10 ("the app writes nothing to disk except the engine's data") holds for files the app writes itself.
