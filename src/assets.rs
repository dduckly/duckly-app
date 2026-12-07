//! Assets compiled into the binary. Only our own icons; nothing is loaded from disk or the network.

use std::borrow::Cow;

use gpui::{AssetSource, Result, SharedString};

/// Path and bytes of every bundled file.
const FILES: &[(&str, &[u8])] = &[
    ("icons/home.svg", include_bytes!("../assets/icons/home.svg")),
    (
        "icons/search.svg",
        include_bytes!("../assets/icons/search.svg"),
    ),
    (
        "icons/addons.svg",
        include_bytes!("../assets/icons/addons.svg"),
    ),
    ("icons/back.svg", include_bytes!("../assets/icons/back.svg")),
    ("icons/play.svg", include_bytes!("../assets/icons/play.svg")),
    (
        "icons/close.svg",
        include_bytes!("../assets/icons/close.svg"),
    ),
    (
        "icons/spinner.svg",
        include_bytes!("../assets/icons/spinner.svg"),
    ),
];

/// The app's asset source, registered once in `main`.
pub struct Assets;

impl AssetSource for Assets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        Ok(FILES
            .iter()
            .find(|(name, _)| *name == path)
            .map(|(_, bytes)| Cow::Borrowed(*bytes)))
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        Ok(FILES
            .iter()
            .filter(|(name, _)| name.starts_with(path))
            .map(|(name, _)| SharedString::from(*name))
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_icon_is_bundled_and_is_svg() {
        for (name, bytes) in FILES {
            let text = std::str::from_utf8(bytes).unwrap();
            assert!(text.starts_with("<svg"), "{name}");
        }
    }

    #[test]
    fn load_finds_a_file_and_misses_others() {
        assert!(Assets.load("icons/home.svg").unwrap().is_some());
        assert!(Assets.load("icons/nope.svg").unwrap().is_none());
    }
}
