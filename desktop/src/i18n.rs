use std::{path::{Path, PathBuf}, sync::OnceLock};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Language {
    pub code: &'static str,
    pub name: &'static str,
    index: usize,
}

pub const LANGUAGES: [Language; 9] = [
    Language { code: "en", name: "English", index: 0 },
    Language { code: "pt", name: "Português", index: 1 },
    Language { code: "es", name: "Español", index: 2 },
    Language { code: "it", name: "Italiano", index: 3 },
    Language { code: "ru", name: "Русский", index: 4 },
    Language { code: "de", name: "Deutsch", index: 5 },
    Language { code: "fr", name: "Français", index: 6 },
    Language { code: "ja", name: "日本語", index: 7 },
    Language { code: "pl", name: "Polski", index: 8 },
];

impl Language {
    /// Looks up display text only; device names and daemon commands stay unchanged.
    pub fn text<'a>(self, source: &'a str) -> &'a str {
        static CATALOG: OnceLock<serde_json::Value> = OnceLock::new();
        let catalog = CATALOG.get_or_init(|| serde_json::from_str(include_str!("translations.json"))
            .expect("validated translation catalog"));
        catalog[source][self.index].as_str().unwrap_or(source)
    }
}

/// Resolves Linux message locales without changing the process locale or audio daemon.
fn system_language(get: impl Fn(&str) -> Option<String>) -> Language {
    let locale = ["LC_ALL", "LC_MESSAGES", "LANG"].into_iter()
        .find_map(|key| get(key).filter(|value| !value.is_empty()));
    let base = |value: &str| value.split(['_', '-', '.', '@']).next().unwrap_or("").to_ascii_lowercase();
    if locale.as_deref().is_some_and(|value| matches!(base(value).as_str(), "c" | "posix")) {
        return LANGUAGES[0];
    }
    let preferences = get("LANGUAGE").unwrap_or_default();
    for value in preferences.split(':').chain(locale.as_deref()) {
        let code = base(value);
        if matches!(code.as_str(), "c" | "posix") { return LANGUAGES[0]; }
        if let Some(language) = LANGUAGES.iter().find(|language| language.code == code) {
            return *language;
        }
    }
    LANGUAGES[0]
}

/// Keeps the language preference separate from theme, hardware and audio settings.
fn preference_path() -> Option<PathBuf> {
    let config = std::env::var_os("XDG_CONFIG_HOME").filter(|value| !value.is_empty()).map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").filter(|value| !value.is_empty())
            .map(|home| PathBuf::from(home).join(".config")))?;
    Some(config.join("srazer/desktop-language"))
}

/// Invalid or missing preferences return to automatic detection.
fn read_preference(path: &Path) -> Option<Language> {
    let code = std::fs::read_to_string(path).ok()?;
    LANGUAGES.into_iter().find(|language| language.code == code.trim())
}

/// Writes only a validated language code, or the automatic-selection marker.
fn write_preference(path: &Path, selected: Option<Language>) -> std::io::Result<()> {
    if let Some(parent) = path.parent() { std::fs::create_dir_all(parent)?; }
    std::fs::write(path, selected.map_or("auto", |language| language.code))
}

pub struct Locale {
    pub selected: Option<Language>,
    system: Language,
}

impl Locale {
    /// Detects the desktop session language and restores any explicit user choice.
    pub fn new() -> Self {
        Self {
            selected: preference_path().and_then(|path| read_preference(&path)),
            system: system_language(|key| std::env::var(key).ok()),
        }
    }

    /// Returns the selected language, following Linux when automatic is selected.
    pub fn language(&self) -> Language { self.selected.unwrap_or(self.system) }

    /// Changes presentation only; preview windows do not write user preferences.
    pub fn select(&mut self, selected: Option<Language>, persist: bool) -> std::io::Result<()> {
        if persist {
            let path = preference_path().ok_or_else(|| std::io::Error::new(
                std::io::ErrorKind::NotFound, "Diretório de configuração indisponível."))?;
            write_preference(&path, selected)?;
        }
        self.selected = selected;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Exercises locale precedence, regional variants, fallback lists and POSIX locales.
    #[test]
    fn linux_message_language() {
        let detect = |values: &[(&str, &str)]| system_language(|key| values.iter()
            .find(|(name, _)| *name == key).map(|(_, value)| value.to_string())).code;
        for (locale, expected) in [("en_US.UTF-8", "en"), ("pt_PT.UTF-8", "pt"),
            ("pt_BR", "pt"), ("es_ES", "es"), ("it_IT", "it"), ("ru_RU", "ru"),
            ("de-DE", "de"), ("fr_FR@euro", "fr"), ("ja_JP", "ja"), ("pl_PL", "pl"),
            ("zh_CN.UTF-8", "en"), ("C.UTF-8", "en"), ("POSIX", "en")] {
            assert_eq!(detect(&[("LANG", locale)]), expected);
        }
        assert_eq!(detect(&[("LANG", "pt_BR"), ("LC_MESSAGES", "de_DE"), ("LC_ALL", "ja_JP")]), "ja");
        assert_eq!(detect(&[("LANG", "pt_BR"), ("LC_MESSAGES", "ru_RU")]), "ru");
        assert_eq!(detect(&[("LANG", "pt_BR"), ("LANGUAGE", "zh:pl_PL:de")]), "pl");
        assert_eq!(detect(&[("LANG", "C.UTF-8"), ("LANGUAGE", "pt:es")]), "en");
        assert_eq!(detect(&[("LC_ALL", ""), ("LANG", "fr_FR")]), "fr");
        assert_eq!(detect(&[("LANG", "pt_BR"), ("LANGUAGE", "zh:C:ja")]), "en");
        assert_eq!(detect(&[("LANG", "pt_BR"), ("LANGUAGE", "zh:ar")]), "pt");
        assert_eq!(detect(&[]), "en");
    }

    /// Ensures every source string has all nine translations and preserves placeholders.
    #[test]
    fn complete_catalog() {
        let catalog: serde_json::Value = serde_json::from_str(include_str!("translations.json")).unwrap();
        for (source, translations) in catalog.as_object().unwrap() {
            let translations = translations.as_array().unwrap();
            assert_eq!(translations.len(), LANGUAGES.len(), "{source}");
            assert_eq!(translations[1].as_str(), Some(source.as_str()));
            for language in LANGUAGES {
                let text = translations[language.index].as_str().unwrap();
                assert!(!text.is_empty(), "{}: {source}", language.code);
                assert_eq!(text.contains("{count}"), source.contains("{count}"), "{source}");
                assert_eq!(language.text(source), text);
            }
        }
        assert_eq!(LANGUAGES[7].text("Razer Kraken Ultimate"), "Razer Kraken Ultimate");
    }

    /// Tests persistence and reverting to automatic without touching user configuration.
    #[test]
    fn preference_round_trip() {
        let path = std::env::temp_dir().join(format!("srazer-language-test-{}", std::process::id()))
            .join("desktop-language");
        assert_eq!(read_preference(&path), None);
        for language in LANGUAGES {
            write_preference(&path, Some(language)).unwrap();
            assert_eq!(read_preference(&path), Some(language));
        }
        write_preference(&path, None).unwrap();
        assert_eq!(read_preference(&path), None);
        std::fs::write(&path, "invalid").unwrap();
        assert_eq!(read_preference(&path), None);
        let mut locale = Locale { selected: None, system: LANGUAGES[1] };
        locale.select(Some(LANGUAGES[7]), false).unwrap();
        assert_eq!(locale.language(), LANGUAGES[7]);
        locale.select(None, false).unwrap();
        assert_eq!(locale.language(), LANGUAGES[1]);
        assert!(locale.select(Some(LANGUAGES[2]), false).is_ok());
        let blocked = path.join("not-a-directory");
        assert!(write_preference(&blocked, Some(LANGUAGES[0])).is_err());
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }
}
