//! The texts' language: the player's pick on the Settings page, else the system's.

use std::sync::LazyLock;

use rbr_lang::{by_code, Language};

/// The language the texts are in with this pick; without one, the system's.
pub fn of(picked: Option<&'static Language>) -> &'static Language {
    picked.unwrap_or_else(system)
}

/// The first of the system's preferred languages there is a translation for, else English.
pub fn system() -> &'static Language {
    static SYSTEM: LazyLock<&Language> = LazyLock::new(|| first_known(sys_locale::get_locales()));
    *SYSTEM
}

/// A locale's language is its first part, whatever its country: `es-MX`, `es_ES`.
fn first_known(locales: impl IntoIterator<Item = String>) -> &'static Language {
    locales
        .into_iter()
        .find_map(|locale| by_code(&locale.split(['-', '_', '.']).next()?.to_ascii_lowercase()))
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_preferred_language_with_a_translation_is_taken() {
        let code = |locales: &[&str]| first_known(locales.iter().map(|l| l.to_string())).code;
        assert_eq!(code(&["es-MX", "en-US"]), "es");
        assert_eq!(code(&["es_ES.UTF-8"]), "es");
        assert_eq!(code(&["tlh-QO", "es", "en"]), "es", "one without a translation is passed over");
        assert_eq!(code(&["en-GB", "es-ES"]), "en");
        assert_eq!(code(&["est-EE"]), "en", "a longer code is another language");
        assert_eq!(code(&["C"]), "en");
        assert_eq!(code(&[]), "en");
    }
}
