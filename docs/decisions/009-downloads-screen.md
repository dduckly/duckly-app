# 009: A Downloads screen

- **Status:** accepted
- **Context:** Torrent streams are downloaded by the engine (engine decisions 034–040). The user wants to see them, keep or share them, delete them and find the folder. The engine offers `downloads()` (a snapshot), `set_keep`, `set_seeding` and `remove_download`, but no live view.
- **Decision:**
  - A Downloads entry in the top bar, next to Settings. The screen lists every download with progress, speed, peers, size, and Keep / Share / Delete (Delete asks first). Share is offered only for kept, complete downloads, as the engine allows.
  - While the screen is open the bridge asks for the list every 2 seconds and right after each command; leaving the screen stops it (the feed is dropped, as with view feeds).
  - "Show in Finder" (Explorer, or the file manager on Linux) opens the folder with the system's open program, no shell. The folder is the engine's default (`<data dir>/torrents`, or `duckly-torrents` in the temporary folder without a data dir); the app does not create it. If the engine ever gets a configurable folder, it should report it so the app stops repeating the default.
- **Consequences:** Polling a snapshot is cheap (a few dozen items) and only runs while the screen is visible. A live downloads view in the engine would replace it.
