# 001: GPUI version

- **Status:** accepted, **tag not yet verified** (see "To verify")
- **Context:** The `gpui` crate on crates.io is frozen at 0.2.2 (October 2025) and lags far behind the code Zed itself builds. Several forks exist (`gpui-pre`, `gpui-ce`, `xgpui`, ...); their types are not interchangeable. Spec decision D1 says: git dependency on `zed-industries/zed`, pinned to a release tag.
- **Decision:** `gpui` and `gpui_platform` both come from `https://github.com/zed-industries/zed`, tag `v1.26.2`, always the **same** tag. The app starts through `gpui_platform::application()`. Switch to crates.io when Zed publishes the standalone release.
- **Consequences:** The first build clones the Zed repository (large) and compiles many crates. If cargo complains about a crate that Zed patches in its own root `Cargo.toml`, copy the `[patch.crates-io]` section from Zed at the same tag into `app/Cargo.toml`.
- **To verify (one command, before the first build):** `git ls-remote --tags https://github.com/zed-industries/zed 'v1.26.*'`. If the tag is missing, pick the newest stable tag, or a `rev = "<sha>"`, and change both lines in `Cargo.toml`. GPUI's API moves between versions: if a signature in `src/` does not match, the compiler error is the source of truth, not this repo's snippets.
