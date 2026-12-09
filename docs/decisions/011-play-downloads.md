# 011: Playing, pausing and continuing downloads

- **Status:** accepted; the first version (playing a finished file from disk) is replaced by engine decision 049.
- **Context:** The Downloads screen lists torrents the engine downloaded. The user wants to play one, and to pause and continue downloading, without that changing whether the file is kept.
- **Decision:**
  - Every download has "Play": the app sends `play_download(id)` and hands the `Playback` to the player from Settings like any stream (the gateway serves it, finished or not). mpv is followed, so progress counts for Continue watching. The app no longer looks for files on disk itself.
  - "Pause" / "Continue" per download (`set_paused`), "Pause all" / "Continue all" at the top (`pause_all`, `resume_all`). The keep choice stays as it is. For a kept file, pausing is the same as stopping sharing, so the separate Share pill is gone.
  - The paused flag is trusted unless bytes are moving (a download that moves bytes is shown as running).
- **Consequences:** Downloads from before engine decision 049 play without progress, and a multi-file one of those cannot be played (the engine does not know which file); the error is shown.
