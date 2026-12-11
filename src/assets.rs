//! Assets compiled into the binary: our own icons and the two bundled fonts. Nothing is
//! loaded from disk or the network.

use std::borrow::Cow;

use gpui::{AssetSource, Result, SharedString};

/// Path and bytes of every bundled file.
const FILES: &[(&str, &[u8])] = &[
    ("icons/home.svg", include_bytes!("../assets/icons/home.svg")),
    (
        "icons/subtitles.svg",
        include_bytes!("../assets/icons/subtitles.svg"),
    ),
    (
        "icons/search.svg",
        include_bytes!("../assets/icons/search.svg"),
    ),
    (
        "icons/addons.svg",
        include_bytes!("../assets/icons/addons.svg"),
    ),
    ("icons/back.svg", include_bytes!("../assets/icons/back.svg")),
    (
        "icons/refresh.svg",
        include_bytes!("../assets/icons/refresh.svg"),
    ),
    ("icons/play.svg", include_bytes!("../assets/icons/play.svg")),
    (
        "icons/close.svg",
        include_bytes!("../assets/icons/close.svg"),
    ),
    (
        "icons/check.svg",
        include_bytes!("../assets/icons/check.svg"),
    ),
    (
        "icons/trash.svg",
        include_bytes!("../assets/icons/trash.svg"),
    ),
    (
        "icons/spinner.svg",
        include_bytes!("../assets/icons/spinner.svg"),
    ),
    (
        "icons/downloads.svg",
        include_bytes!("../assets/icons/downloads.svg"),
    ),
    (
        "icons/settings.svg",
        include_bytes!("../assets/icons/settings.svg"),
    ),
    (
        "icons/pause.svg",
        include_bytes!("../assets/icons/pause.svg"),
    ),
    (
        "icons/volume.svg",
        include_bytes!("../assets/icons/volume.svg"),
    ),
    (
        "icons/muted.svg",
        include_bytes!("../assets/icons/muted.svg"),
    ),
    (
        "icons/fullscreen.svg",
        include_bytes!("../assets/icons/fullscreen.svg"),
    ),
    (
        "icons/exit-fullscreen.svg",
        include_bytes!("../assets/icons/exit-fullscreen.svg"),
    ),
    (
        "icons/rewind.svg",
        include_bytes!("../assets/icons/rewind.svg"),
    ),
    (
        "icons/forward.svg",
        include_bytes!("../assets/icons/forward.svg"),
    ),
];

/// The fonts of the design (`theme::SANS`, `theme::MONO`), both under the SIL Open Font
/// License (`assets/fonts/OFL-*.txt`). Registered once in `main`.
const FONTS: &[&[u8]] = &[
    include_bytes!("../assets/fonts/InstrumentSans-Regular.ttf"),
    include_bytes!("../assets/fonts/InstrumentSans-Medium.ttf"),
    include_bytes!("../assets/fonts/InstrumentSans-SemiBold.ttf"),
    include_bytes!("../assets/fonts/InstrumentSans-Bold.ttf"),
    include_bytes!("../assets/fonts/JetBrainsMono-Regular.ttf"),
    include_bytes!("../assets/fonts/JetBrainsMono-Medium.ttf"),
];

/// The bundled fonts, as GPUI's text system takes them.
pub fn fonts() -> Vec<Cow<'static, [u8]>> {
    FONTS.iter().map(|bytes| Cow::Borrowed(*bytes)).collect()
}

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
    fn every_font_is_a_truetype_file() {
        assert_eq!(fonts().len(), 6);
        for bytes in FONTS {
            assert_eq!(bytes.get(..4), Some(&[0, 1, 0, 0][..]));
        }
    }

    #[test]
    fn load_finds_a_file_and_misses_others() {
        assert!(Assets.load("icons/home.svg").unwrap().is_some());
        assert!(Assets.load("icons/nope.svg").unwrap().is_none());
    }
}
