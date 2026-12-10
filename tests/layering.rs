//! Dependency rules of the app (duckly-app.md, section 4), checked on the sources.
//! Runs with `cargo test`, so CI enforces it.

use std::error::Error;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

type Result<T> = std::result::Result<T, Box<dyn Error>>;

const ROOT: &str = env!("CARGO_MANIFEST_DIR");

/// Engine crates the app must never name: only the `duckly` facade is allowed.
const FORBIDDEN_ENGINE_CRATES: &[&str] = &[
    "duckly-core",
    "duckly-engine",
    "duckly-net",
    "duckly-store",
    "duckly-stremio",
    "duckly-ports",
];

/// Things only `bridge/` may touch.
const IO: &[&str] = &[
    "tokio",
    "std::process",
    "std::fs",
    "reqwest",
    "crate::bridge",
    "duckly_video",
];

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) -> io::Result<()> {
    for entry in fs::read_dir(dir)? {
        let path = entry?.path();
        if path.is_dir() {
            rust_files(&path, out)?;
        } else if path.extension().is_some_and(|ext| ext == "rs") {
            out.push(path);
        }
    }
    Ok(())
}

fn sources() -> Result<Vec<PathBuf>> {
    let mut files = Vec::new();
    rust_files(&Path::new(ROOT).join("src"), &mut files)?;
    Ok(files)
}

fn file_name(path: &Path) -> &str {
    path.file_name()
        .and_then(|n| n.to_str())
        .unwrap_or_default()
}

fn in_dir(path: &Path, dir: &str) -> bool {
    path.components().any(|c| c.as_os_str() == dir)
}

/// Lines of the file that are not comments.
fn code(path: &Path) -> Result<Vec<String>> {
    Ok(fs::read_to_string(path)?
        .lines()
        .filter(|line| !line.trim_start().starts_with("//"))
        .map(str::to_owned)
        .collect())
}

fn violations(files: &[PathBuf], banned: &[&str]) -> Result<Vec<String>> {
    let mut found = Vec::new();
    for path in files {
        for (number, line) in code(path)?.iter().enumerate() {
            for word in banned {
                if line.contains(word) {
                    found.push(format!("{}:{}: `{word}`", path.display(), number + 1));
                }
            }
        }
    }
    Ok(found)
}

#[test]
fn only_the_facade_is_a_dependency() -> Result<()> {
    let manifest = fs::read_to_string(Path::new(ROOT).join("Cargo.toml"))?;
    for name in FORBIDDEN_ENGINE_CRATES {
        assert!(!manifest.contains(name), "Cargo.toml names {name}");
    }
    for path in sources()? {
        for line in code(&path)? {
            for name in FORBIDDEN_ENGINE_CRATES {
                let ident = name.replace('-', "_");
                assert!(!line.contains(&ident), "{} uses {ident}", path.display());
            }
        }
    }
    Ok(())
}

#[test]
fn models_and_pure_modules_know_neither_gpui_nor_io() -> Result<()> {
    let pure: Vec<PathBuf> = sources()?
        .into_iter()
        .filter(|p| {
            file_name(p) == "model.rs"
                || matches!(
                    file_name(p),
                    "navigator.rs"
                        | "action.rs"
                        | "text_buffer.rs"
                        | "outcomes.rs"
                        | "toasts.rs"
                        | "languages.rs"
                        | "splice.rs"
                )
        })
        .collect();
    assert!(pure.len() >= 7, "expected the pure modules, found {pure:?}");
    let mut banned = vec!["gpui"];
    banned.extend_from_slice(IO);
    let found = violations(&pure, &banned)?;
    assert!(
        found.is_empty(),
        "layering violations:\n{}",
        found.join("\n")
    );
    Ok(())
}

#[test]
fn views_and_widgets_know_no_io() -> Result<()> {
    let drawing: Vec<PathBuf> = sources()?
        .into_iter()
        .filter(|p| file_name(p) == "view.rs" || in_dir(p, "widgets"))
        .collect();
    assert!(
        drawing.len() >= 5,
        "expected the views and widgets, found {drawing:?}"
    );
    let found = violations(&drawing, IO)?;
    assert!(
        found.is_empty(),
        "layering violations:\n{}",
        found.join("\n")
    );
    Ok(())
}

#[test]
fn no_unwrap_expect_or_panic_outside_tests() -> Result<()> {
    let mut found = Vec::new();
    for path in sources()? {
        // Everything after the first `#[cfg(test)]` is test code.
        for (number, line) in code(&path)?.iter().enumerate() {
            if line.contains("#[cfg(test)]") {
                break;
            }
            for word in [
                ".unwrap()",
                ".expect(",
                "panic!(",
                "todo!(",
                "unimplemented!(",
            ] {
                if line.contains(word) {
                    found.push(format!("{}:{}: `{word}`", path.display(), number + 1));
                }
            }
        }
    }
    assert!(found.is_empty(), "forbidden calls:\n{}", found.join("\n"));
    Ok(())
}

#[test]
fn images_come_only_as_bytes_from_the_engine() -> Result<()> {
    // Spec 6: GPUI must never load an image from a URL (that would bypass the engine's
    // network rules). The only `img(` is in the poster widget, and it takes an
    // `Arc<Image>` built from engine bytes.
    for path in sources()? {
        let name = relative(&path);
        for line in shipped_code(&path)? {
            for banned in [
                "SharedUri",
                "ImageSource::Resource",
                "Resource::Uri",
                "gpui::img",
            ] {
                assert!(
                    !line.contains(banned),
                    "{name} loads an image from a URL: {line}"
                );
            }
            if line.contains("img(") {
                assert!(
                    name == "src/widgets/poster.rs" && line.contains("img(image)"),
                    "{name} uses img() outside the poster widget: {line}"
                );
            }
        }
    }
    Ok(())
}

/// Lines of a file before its `#[cfg(test)]` module, without comment lines.
fn shipped_code(path: &Path) -> Result<Vec<String>> {
    Ok(code(path)?
        .into_iter()
        .take_while(|line| !line.contains("#[cfg(test)]"))
        .collect())
}

fn relative(path: &Path) -> String {
    path.strip_prefix(ROOT)
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/")
}

#[test]
fn only_allowlisted_crates_are_dependencies() -> Result<()> {
    // Spec section 4. Anything else needs a decision note first.
    const ALLOWED: &[&str] = &[
        "duckly",
        "gpui",
        "gpui_platform",
        "tokio",
        "futures",
        "tracing",
        "tracing-subscriber",
        "directories",
        "thiserror",
        // Decision 012: the built-in player (our own crate, the one place with `unsafe`)
        // and the image type its frames are handed to GPUI in.
        "duckly-video",
        "image",
        // Decision 014: the app icon in the Windows executable (build dependency).
        "winresource",
    ];
    let manifest = fs::read_to_string(Path::new(ROOT).join("Cargo.toml"))?;
    let mut in_dependencies = false;
    for line in manifest.lines().map(str::trim) {
        if line.starts_with('[') {
            in_dependencies = matches!(
                line,
                "[dependencies]" | "[dev-dependencies]" | "[build-dependencies]"
            );
            continue;
        }
        if !in_dependencies || line.is_empty() || line.starts_with('#') {
            continue;
        }
        let name = line.split('=').next().unwrap_or_default().trim();
        assert!(ALLOWED.contains(&name), "{name} is not on the allowlist");
    }
    Ok(())
}

#[test]
fn only_the_player_starts_processes_and_never_a_shell() -> Result<()> {
    // Spec sections 7 and 10: argument vector, no shell.
    const SHELLS: &[&str] = &[
        "\"sh\"",
        "\"bash\"",
        "\"zsh\"",
        "\"cmd\"",
        "\"powershell\"",
        "\"-c\"",
        "\"/C\"",
    ];
    for path in sources()? {
        let name = relative(&path);
        for line in shipped_code(&path)? {
            if name != "src/bridge/player.rs" {
                assert!(
                    !line.contains("std::process") && !line.contains("Command::new"),
                    "{name} starts a process: {line}"
                );
            }
            for shell in SHELLS {
                assert!(!line.contains(shell), "{name} mentions a shell: {line}");
            }
        }
    }
    Ok(())
}

#[test]
fn tokio_stays_in_the_bridge() -> Result<()> {
    for path in sources()? {
        let name = relative(&path);
        if name.starts_with("src/bridge/") {
            continue;
        }
        for line in code(&path)? {
            assert!(!line.contains("tokio"), "{name} uses tokio: {line}");
        }
    }
    Ok(())
}

#[test]
fn libmpv_stays_in_the_bridge() -> Result<()> {
    // Decision 012: the video crate (libmpv, threads, `unsafe` inside) is reached only
    // through `bridge/video.rs`.
    for path in sources()? {
        let name = relative(&path);
        if name == "src/bridge/video.rs" {
            continue;
        }
        for line in code(&path)? {
            assert!(
                !line.contains("duckly_video"),
                "{name} uses duckly_video: {line}"
            );
        }
    }
    Ok(())
}

#[test]
fn only_the_video_crate_may_use_unsafe() -> Result<()> {
    let main = fs::read_to_string(Path::new(ROOT).join("src/main.rs"))?;
    assert!(main.contains("#![forbid(unsafe_code)]"));
    let manifest = fs::read_to_string(Path::new(ROOT).join("Cargo.toml"))?;
    assert!(manifest.contains("unsafe_code = \"forbid\""));
    Ok(())
}

#[test]
fn no_addon_or_content_url_is_built_in() -> Result<()> {
    // Spec 1 and 5.1: no built-in addons, nothing suggested or prefilled. The demo data
    // may only use the reserved `.invalid` domain, which never resolves.
    for path in sources()? {
        let name = relative(&path);
        for line in shipped_code(&path)? {
            if line.contains("://") {
                assert!(
                    line.contains(".invalid"),
                    "{name} has a built-in URL: {line}"
                );
            }
        }
    }
    Ok(())
}

#[test]
fn every_icon_file_is_bundled() -> Result<()> {
    let assets = fs::read_to_string(Path::new(ROOT).join("src/assets.rs"))?;
    for entry in fs::read_dir(Path::new(ROOT).join("assets/icons"))? {
        let path = entry?.path();
        let file = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or_default();
        assert!(
            assets.contains(&format!("assets/icons/{file}")),
            "{file} is not in src/assets.rs"
        );
    }
    Ok(())
}
