# 012: A built-in player (libmpv)

- **Status:** accepted. Changes spec decision D6 (no player inside the app) for the app: a
  video can now play in a screen of its own inside the window. The external players of
  decision 004 stay as they were.
- **Context:** The user asked for playback inside the app. External players report no
  progress, apart from mpv over its control socket (decision 008), and that socket does not
  work on Windows. The engine already serves everything a player needs: `PlayHandle` (the
  address or the gateway link, headers, subtitles, the resume position) and `PlayerReport`
  (engine decisions 043 and 046). The engine does not change.
- **Decision:**
  1. **libmpv does the playing.** It handles demuxing, decoding (with hardware decoding,
     copied back to memory), audio output and subtitles. IINA and mpv use the same library,
     so it plays the MKV, HEVC and DTS files torrents often carry. AVFoundation and Media
     Foundation cannot play all of these.
  2. **It is loaded at run time** (`dlopen` on macOS, `LoadLibraryExW` on Windows) by a new
     workspace crate, `crates/video` (`duckly-video`). It is the only crate that uses
     `unsafe`, and each `unsafe` block has a `SAFETY` note. The app keeps
     `forbid(unsafe_code)`. Nothing links against mpv at build time, so the app builds and
     starts without libmpv and falls back to the external players.
     - **Search order:** `DUCKLY_LIBMPV` (a full path, for development), then the
       executable's folder (and `../Frameworks` in a macOS app bundle).
     - **macOS:** then the Homebrew and MacPorts folders.
     - **Windows:** only the executable's folder, so no DLL is picked up from the current
       folder.
     - **Version:** client API 2.0 (mpv 0.35) or newer is required.
  3. **How frames reach the screen.** mpv's software renderer (render API `sw`) draws each
     frame in BGRA into memory at the video's own size, at most 1920×1080. The app makes a
     GPUI `RenderImage` of it and paints it with `Window::paint_image`, fitted to the window.
     Each new frame retires the one before, and retired frames are removed from GPUI's
     sprite atlas (`drop_image`). Rejected alternatives:
     - **GPUI's `surface` element:** it shows a `CVPixelBuffer`, so it is macOS only and
       would need CoreVideo and IOSurface bindings.
     - **mpv's `wid` embedding:** a native child window over GPUI, with no way to draw our
       controls on top.
     - **The OpenGL render API:** GPUI has no OpenGL context.

     Cost: colour conversion (and scaling, for videos above 1080p) runs on the CPU, on one
     thread. 4K videos are shown at 1080p.
  4. **mpv runs nothing of its own.**
     - Turned off: `ytdl=no`, `load-scripts=no`, `input-default-bindings=no`,
       `osd-level=0`.
     - Addresses: only http and https, through the same `check_scheme` as the external
       players.
     - Request headers: sent through `http-header-fields`. A header that contains a line
       break is refused.
     - Subtitles from addons: http and https only. The engine's `PlayHandle` carries only
       the subtitles of queries that are already live, so the player opens a subtitles query
       for the video while it plays (`Bridge::subtitles`) and adds each new file as it arrives,
       named after its addon. Files open before the video are added once it is open. A file in
       the preferred language is shown if no subtitle shows yet and the user has not picked one
       (Off counts as a pick). Downloads pass their `video` (engine decision 049) for this.
     - The streams panel has a Subtitles tab next to Streams: the same query, by language,
       with its own Refresh and "Why?". A file picked there goes with Play and is shown from
       the start; its query being live also puts its files into the `PlayHandle`. The user's
       audio and subtitle languages go to mpv as `alang` and `slang`.
     - Logging: the stream address is never logged.
  5. **Progress:** the same `Tracker` as decision 008 turns the player's position, pause
     and end into `PlayerReport`s. Continue watching now works on macOS and Windows.
     Closing the player sends `Stopped`, which saves the position and stops a torrent from
     being served.
  6. **The screen:** `Route::Player` takes the whole window, with no top bar.
     - **Layout:** the title and Back on top. Below: the seek bar, play/pause, ±10 s,
       volume, the time, a panel for audio and subtitle tracks, and full screen.
     - **Controls:** they hide after 3 s without mouse movement while the video plays.
     - **Keys:** Space or K, ← → or J L, ↑ ↓, M, C, F, and Esc (leaves full screen first,
       then the player).
     - **At the end:** the player goes back by itself. If the video cannot be played, it
       shows mpv's reason.
  7. **Settings:** Player gets "Duckly" (`builtin` in `app-settings.conf`). "Automatic"
     now means the built-in player when libmpv is installed, and otherwise the order of
     decision 004. If "Duckly" is chosen but cannot run, the external player is used and
     a note says why.
  8. **New allowlisted dependencies** (`tests/layering.rs`):
     - `duckly-video`: our own path crate.
     - `image` 0.25, without features: GPUI already builds it. It is needed for
       `image::Frame`, the type `RenderImage` is made from.
- **Consequences:**
  - **Development setup:**
    - **macOS:** `brew install mpv`.
    - **Windows:** put `libmpv-2.dll` next to `duckly-app.exe`, for example from an
      `mpv-dev` archive of the mpv Windows builds.
  - **Release packaging does not bundle libmpv yet.** Bundling needs a licence decision
    first. Common libmpv builds, including Homebrew's and the usual Windows builds, are
    GPL. Shipping one with the app puts the bundle under the GPL. A libmpv built with
    `-Dgpl=false` stays under the LGPL.
  - **Not done yet:**
    - GPU presentation without the CPU copy (macOS `surface`, D3D11).
    - 4K at full resolution.
    - Chapters, next episode, picture-in-picture.
    - Testing on Linux.
  - **Spec 6 (images only as bytes from the engine) still holds for GPUI:** frames come
    from libmpv's decoder, and GPUI never loads an image from an address.
  - **Spec 10 (the app writes nothing outside its data folder):** mpv's cache stays in
    memory, because `cache-on-disk` is off by default.
