# 017: A Windows installer

- **Status:** accepted, unverified (written without a Windows runner at hand)
- **Context:** The Windows release was a zip: the exe, libmpv and its DLLs, to unpack
  somewhere by hand, with no Start menu entry and no uninstaller.
- **Decision:** the release workflow also builds an installer with **Inno Setup 6**
  (`packaging/windows/duckly.iss`), from the same files as the zip:
  - installs for the current user by default (`{autopf}`, no administrator), or for
    everyone when the user picks it;
  - a Start menu entry, an optional desktop shortcut, the app icon, an uninstaller, and
    "Launch Duckly" at the end;
  - one for x64 and one for arm64 (`ArchitecturesAllowed`).
  Inno Setup is on GitHub's Windows images; where it is missing (the arm64 image, say)
  the step installs it with Chocolatey, and without it only the zip is released.
- **Not done:** code signing (Windows SmartScreen will warn, like an unsigned app on
  macOS), automatic updates.
