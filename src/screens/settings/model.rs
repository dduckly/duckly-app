//! The engine's preferences as the Settings screen edits them (engine decision 045).
//! Pure: every edit returns the whole new `Preferences`, which the screen sends with
//! `SetPreferences`; the app never stores them itself.

use duckly::model::{LangTag, Preferences, Resolution};

/// Languages offered in the pickers: the engine's known codes (ISO 639-1) and names.
pub const LANGUAGES: [(&str, &str); 25] = [
    ("en", "English"),
    ("sr", "Serbian"),
    ("hr", "Croatian"),
    ("bs", "Bosnian"),
    ("sl", "Slovenian"),
    ("mk", "Macedonian"),
    ("bg", "Bulgarian"),
    ("de", "German"),
    ("fr", "French"),
    ("es", "Spanish"),
    ("it", "Italian"),
    ("pt", "Portuguese"),
    ("ru", "Russian"),
    ("pl", "Polish"),
    ("cs", "Czech"),
    ("nl", "Dutch"),
    ("sv", "Swedish"),
    ("tr", "Turkish"),
    ("el", "Greek"),
    ("ro", "Romanian"),
    ("hu", "Hungarian"),
    ("ar", "Arabic"),
    ("ja", "Japanese"),
    ("ko", "Korean"),
    ("zh", "Chinese"),
];

/// Quality choices, as the design lists them; `None` is Auto.
pub const QUALITIES: [(&str, Option<Resolution>); 4] = [
    ("4K", Some(Resolution::P2160)),
    ("1080p", Some(Resolution::P1080)),
    ("720p", Some(Resolution::P720)),
    ("Auto", None),
];

/// The name of a language code, or the code itself in capitals when it is not listed.
pub fn language_name(code: &str) -> String {
    LANGUAGES
        .iter()
        .find(|(known, _)| *known == code)
        .map_or_else(|| code.to_uppercase(), |(_, name)| (*name).to_owned())
}

/// The preferred subtitle language.
pub fn subtitle(prefs: &Preferences) -> Option<&str> {
    prefs.subtitle_langs.first().map(LangTag::as_str)
}

/// The fallback subtitle language.
pub fn fallback(prefs: &Preferences) -> Option<&str> {
    prefs.subtitle_langs.get(1).map(LangTag::as_str)
}

/// The preferred audio language.
pub fn audio(prefs: &Preferences) -> Option<&str> {
    prefs.audio_langs.first().map(LangTag::as_str)
}

/// A new preferred subtitle language; the fallback stays unless it is the same one.
pub fn with_subtitle(prefs: &Preferences, code: &str) -> Preferences {
    let mut langs = vec![LangTag::new(code)];
    if let Some(old) = fallback(prefs).filter(|old| *old != code) {
        langs.push(LangTag::new(old));
    }
    Preferences {
        subtitle_langs: langs,
        ..prefs.clone()
    }
}

/// A new fallback subtitle language, or none.
pub fn with_fallback(prefs: &Preferences, code: Option<&str>) -> Preferences {
    let mut langs: Vec<LangTag> = prefs.subtitle_langs.iter().take(1).cloned().collect();
    if let Some(code) = code.filter(|code| Some(*code) != subtitle(prefs)) {
        langs.push(LangTag::new(code));
    }
    Preferences {
        subtitle_langs: langs,
        ..prefs.clone()
    }
}

/// A new preferred audio language; the others keep their order after it.
pub fn with_audio(prefs: &Preferences, code: &str) -> Preferences {
    let mut langs = vec![LangTag::new(code)];
    langs.extend(
        prefs
            .audio_langs
            .iter()
            .filter(|lang| lang.as_str() != code)
            .cloned(),
    );
    Preferences {
        audio_langs: langs,
        ..prefs.clone()
    }
}

/// A new preferred quality; `None` is Auto.
pub fn with_quality(prefs: &Preferences, quality: Option<Resolution>) -> Preferences {
    Preferences {
        quality,
        ..prefs.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn codes(langs: &[LangTag]) -> Vec<&str> {
        langs.iter().map(LangTag::as_str).collect()
    }

    #[test]
    fn subtitles_keep_a_different_fallback() {
        let prefs = with_fallback(&Preferences::default(), Some("sr"));
        assert_eq!(codes(&prefs.subtitle_langs), ["en", "sr"]);
        let prefs = with_subtitle(&prefs, "de");
        assert_eq!(codes(&prefs.subtitle_langs), ["de", "sr"]);
        // The fallback equal to the new preferred one goes away.
        let prefs = with_subtitle(&prefs, "sr");
        assert_eq!(codes(&prefs.subtitle_langs), ["sr"]);
        let prefs = with_fallback(&prefs, Some("sr"));
        assert_eq!(codes(&prefs.subtitle_langs), ["sr"]);
        let prefs = with_fallback(&with_fallback(&prefs, Some("en")), None);
        assert_eq!(codes(&prefs.subtitle_langs), ["sr"]);
    }

    #[test]
    fn audio_moves_the_choice_first_and_quality_is_replaced() {
        let prefs = with_audio(&with_audio(&Preferences::default(), "sr"), "en");
        assert_eq!(codes(&prefs.audio_langs), ["en", "sr"]);
        let prefs = with_quality(&prefs, Some(Resolution::P1080));
        assert_eq!(prefs.quality, Some(Resolution::P1080));
        assert_eq!(audio(&prefs), Some("en"));
    }

    #[test]
    fn languages_have_names() {
        assert_eq!(language_name("sr"), "Serbian");
        assert_eq!(language_name("xx"), "XX");
    }
}
