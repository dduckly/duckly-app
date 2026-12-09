//! Language names from the tags files and addons use (`eng`, `en`, `en-US`). Pure.

use crate::screens::settings::language_name;

/// Three-letter language tags (ISO 639-2, as files carry them) of the languages the app
/// names, with their two-letter tags.
const THREE_LETTER: [(&str, &str); 36] = [
    ("eng", "en"),
    ("srp", "sr"),
    ("scc", "sr"),
    ("hrv", "hr"),
    ("scr", "hr"),
    ("bos", "bs"),
    ("slv", "sl"),
    ("mkd", "mk"),
    ("mac", "mk"),
    ("bul", "bg"),
    ("ger", "de"),
    ("deu", "de"),
    ("fre", "fr"),
    ("fra", "fr"),
    ("spa", "es"),
    ("ita", "it"),
    ("por", "pt"),
    ("rus", "ru"),
    ("pol", "pl"),
    ("cze", "cs"),
    ("ces", "cs"),
    ("dut", "nl"),
    ("nld", "nl"),
    ("swe", "sv"),
    ("tur", "tr"),
    ("gre", "el"),
    ("ell", "el"),
    ("rum", "ro"),
    ("ron", "ro"),
    ("hun", "hu"),
    ("ara", "ar"),
    ("jpn", "ja"),
    ("kor", "ko"),
    ("chi", "zh"),
    ("zho", "zh"),
    ("und", ""),
];

/// A language's name from a tag such as `eng`, `en` or `en-US`; `None` when unknown.
pub fn language(tag: &str) -> Option<String> {
    let tag = tag.trim().to_lowercase();
    let base = tag.split(['-', '_']).next().unwrap_or_default();
    let two = THREE_LETTER
        .iter()
        .find(|(three, _)| *three == base)
        .map_or(base, |(_, two)| *two);
    (!two.is_empty()).then(|| language_name(two))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_and_three_letter_tags_name_the_same_language() {
        assert_eq!(language("eng").as_deref(), Some("English"));
        assert_eq!(language("en-US").as_deref(), Some("English"));
        assert_eq!(language("srp").as_deref(), Some("Serbian"));
        assert_eq!(language("und"), None);
        assert_eq!(language(""), None);
    }
}
