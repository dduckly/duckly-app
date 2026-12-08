# 011: Playing a finished download

- **Status:** accepted
- **Context:** The Downloads screen lists torrents the engine downloaded. The user wants to play one from there. The engine has no "play this download" command; it plays only streams of a live streams query.
- **Decision:**
  - A finished download gets "Play". The bridge finds its file in the engine's download folder (`download_folder()`) by the torrent's name, which must be one plain path part (no `..`, no separators), so nothing outside that folder is reached. A single file is played as it is; for a folder the largest file with a video ending is played, at most three folders deep, without following links.
  - The player is the one Settings pick (decision 010); the path is exactly one argument, after `--` for mpv, like a link. This extends spec 7 ("http and https only"), which is about addresses from addons: a file the engine itself downloaded into its folder is not one of them.
  - Not followed for progress: the engine applies `PlayerReport`s only to a playback it prepared.
- **Consequences:** Unfinished downloads cannot be played from here; "Continue download" finishes them. An engine command that prepares a playback for a download (through the gateway, with progress) would replace this and also play unfinished ones.
