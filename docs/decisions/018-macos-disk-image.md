# 018: A macOS disk image

- **Status:** accepted, unverified (written without a macOS runner at hand)
- **Context:** The macOS release was a zip of Duckly.app. Unpacked in Downloads, the app
  stayed there; nothing showed that it belongs in Applications.
- **Decision:** the release workflow ships a **disk image** instead of the zip
  (`scripts/dmg-macos.sh`): Duckly.app and a link to `/Applications` side by side, so
  installing is one drag in Finder. Built with `hdiutil` (on every macOS runner, no new
  tool), compressed (UDZO), checked with `hdiutil verify`. The app is copied with `ditto`,
  so its ad hoc signature stays intact.
- **The window** is small (520 x 320), without toolbar or status bar, with 112 px icons
  and a background (`packaging/macos/background*.png`, drawn by `make-background.py`):
  the app's dark background, a curved amber arrow from Duckly to Applications, and a
  line of help. The layout is written by **dmgbuild** (`packaging/macos/dmg-settings.py`,
  installed with pipx in the workflow), which writes Finder's `.DS_Store` itself.
  Scripting Finder through AppleScript was tried first: it needs the Automation
  permission (error -1743 in Terminal), which a build should not depend on. Without
  dmgbuild the script makes a plain image (a warning, not a failure). The volume shows
  the app's icon.
- **Release notes** start with `packaging/release-notes.md`: how to install, and how to
  open the app the first time while it is not signed with a Developer ID (Privacy &
  Security → Open Anyway).
- **Not done:**
  - Developer ID signing and notarization. They need the paid Apple Developer Program;
    with it, `codesign` takes the identity, `--options runtime` and `--timestamp`, and
    the disk image goes through `xcrun notarytool submit --wait` and
    `xcrun stapler staple`, with the certificate and the API key as workflow secrets.
