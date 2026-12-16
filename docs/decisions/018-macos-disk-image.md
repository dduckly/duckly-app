# 018: A macOS disk image

- **Status:** accepted, unverified (written without a macOS runner at hand)
- **Context:** The macOS release was a zip of Duckly.app. Unpacked in Downloads, the app
  stayed there; nothing showed that it belongs in Applications.
- **Decision:** the release workflow ships a **disk image** instead of the zip
  (`scripts/dmg-macos.sh`): Duckly.app and a link to `/Applications` side by side, so
  installing is one drag in Finder. Built with `hdiutil` (on every macOS runner, no new
  tool), compressed (UDZO), checked with `hdiutil verify`. The app is copied with `ditto`,
  so its ad hoc signature stays intact.
- **Release notes** start with `packaging/release-notes.md`: how to install, and how to
  open the app the first time while it is not signed with a Developer ID (Privacy &
  Security → Open Anyway).
- **Not done:**
  - a background picture with an arrow and fixed icon positions;
  - Developer ID signing and notarization. They need the paid Apple Developer Program;
    with it, `codesign` takes the identity, `--options runtime` and `--timestamp`, and
    the disk image goes through `xcrun notarytool submit --wait` and
    `xcrun stapler staple`, with the certificate and the API key as workflow secrets.
