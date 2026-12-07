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
                    "navigator.rs" | "action.rs" | "text_buffer.rs" | "outcomes.rs" | "toasts.rs"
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
fn no_posters_through_gpui_img() -> Result<()> {
    // Poster bytes come from the engine; `img()` with a URL would bypass its network rules.
    let found = violations(&sources()?, &["img(", "gpui::img"])?;
    assert!(
        found.is_empty(),
        "img() is not allowed:\n{}",
        found.join("\n")
    );
    Ok(())
}
