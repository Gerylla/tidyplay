//! Sprache der Ausgaben: Deutsch auf deutschen Systemen, sonst Englisch.
//!
//! Reihenfolge: Umgebungsvariable TIDYPLAY_LANG, `language` in config.toml, System.
//! Beide Fassungen stehen im Code direkt nebeneinander, so kann keine fehlen.

use std::sync::OnceLock;

/// Wie `format!`, aber mit deutschem und englischem Text.
macro_rules! t {
    ($de:literal, $en:literal $(, $($arg:tt)*)?) => {
        if $crate::lang::german() { format!($de $(, $($arg)*)?) } else { format!($en $(, $($arg)*)?) }
    };
}
pub(crate) use t;

/// Feste Texte ohne Platzhalter.
pub fn pick(de: &'static str, en: &'static str) -> &'static str {
    if german() { de } else { en }
}

pub fn german() -> bool {
    static GERMAN: OnceLock<bool> = OnceLock::new();
    *GERMAN.get_or_init(|| detect(|key| std::env::var(key).ok(), configured()))
}

/// Liest nur `language`. Absichtlich ohne config::load: Das meldet Fehler, und dafür
/// muss die Sprache schon feststehen.
fn configured() -> Option<String> {
    let text = std::fs::read_to_string(crate::paths::config().join("config.toml")).ok()?;
    let table: toml::Table = toml::from_str(&text).ok()?;
    table.get("language")?.as_str().map(str::to_string)
}

/// "de_AT.UTF-8" -> Deutsch, "en" -> Englisch, alles andere -> None.
fn parse(value: &str) -> Option<bool> {
    match value.split(['_', '-', '.', '@']).next().unwrap_or_default().to_lowercase().as_str() {
        "de" => Some(true),
        "en" => Some(false),
        _ => None,
    }
}

fn detect(env: impl Fn(&str) -> Option<String>, configured: Option<String>) -> bool {
    let env = |key: &str| env(key).filter(|v| !v.is_empty());
    if let Some(german) = env("TIDYPLAY_LANG").as_deref().and_then(parse).or(configured.as_deref().and_then(parse)) {
        return german;
    }
    let locale = ["LC_ALL", "LC_MESSAGES", "LANG"].into_iter().find_map(env).unwrap_or_default();
    if matches!(locale.split('.').next(), Some("" | "C" | "POSIX")) {
        return false;
    }
    // LANGUAGE ist die Wunschliste des Nutzers, z.B. "fr:de". Die erste bekannte gilt.
    let wishes = env("LANGUAGE").unwrap_or_default();
    wishes.split(':').chain([locale.as_str()]).find_map(parse).unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn german_with(vars: &[(&str, &str)], configured: Option<&str>) -> bool {
        detect(
            |key| vars.iter().find(|(k, _)| *k == key).map(|(_, v)| v.to_string()),
            configured.map(str::to_string),
        )
    }

    #[test]
    fn follows_the_system() {
        for lang in ["de_AT.UTF-8", "de_DE.UTF-8", "de_CH@euro", "de"] {
            assert!(german_with(&[("LANG", lang)], None), "{lang}");
        }
        for lang in ["en_US.UTF-8", "fr_FR.UTF-8", "C.UTF-8", "POSIX", "", "den_CA"] {
            assert!(!german_with(&[("LANG", lang)], None), "{lang}");
        }
        assert!(!german_with(&[], None));
        assert!(!german_with(&[("LANG", "de_AT.UTF-8"), ("LC_ALL", "en_US.UTF-8")], None));
        assert!(!german_with(&[("LANG", "de_AT.UTF-8"), ("LANGUAGE", "en_US:de")], None));
        assert!(german_with(&[("LANG", "fr_FR.UTF-8"), ("LANGUAGE", "fr:de:en")], None));
    }

    #[test]
    fn setting_beats_the_system() {
        let system = [("LANG", "de_AT.UTF-8")];
        assert!(!german_with(&system, Some("en")));
        assert!(german_with(&system, Some("klingonisch")));
        assert!(german_with(&[("LANG", "en_US.UTF-8"), ("TIDYPLAY_LANG", "de")], Some("en")));
    }
}
