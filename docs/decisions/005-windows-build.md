# 005: Windows build with MinGW-w64

- **Status:** accepted, unverified on Windows
- **Context:** Spec decision D3: macOS first, code kept cross-platform. The developer builds on a Mac.
- **Decision:** `scripts/build-windows.sh` cross-builds `x86_64-pc-windows-gnu` with MinGW-w64 (`.cargo/config.toml` sets the linker and links the MinGW runtime statically). It builds the **debug** profile: GPUI precompiles its Windows shaders with `fxc.exe` only when a release build runs on Windows itself; built elsewhere, the debug path compiles them at startup. Dependencies are optimized in dev builds anyway.
- **Platform differences in the app:** the transparent title bar is macOS only (Windows keeps its window buttons); shortcuts use Ctrl instead of Cmd and Alt+Left for Back; the system "open" program is `explorer`; IINA is never looked for.
- **Risks:** Zed supports only the MSVC toolchain on Windows. If linking DirectX or DirectComposition fails with MinGW, build on Windows (MSVC) or in CI on `windows-latest` instead. `aws-lc-sys` (TLS crypto in the engine) may need `cmake` and `nasm` to cross-build.
