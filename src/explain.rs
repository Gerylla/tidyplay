//! Macht aus Proton-Logs Sätze, mit denen man etwas anfangen kann.

use std::path::Path;

/// (Suchtext im Log in Kleinbuchstaben, Erklärung)
const KNOWN: &[(&[&str], &str)] = &[
    (
        &["no space left on device", "nicht genug speicher", "auf dem gerät ist kein speicherplatz"],
        "Die Festplatte ist voll. Schaffe etwas Platz und versuche es noch einmal.",
    ),
    (
        &["temporary failure in name resolution", "name or service not known", "network is unreachable", "urlopen error"],
        "Beim ersten Start lädt tidyplay einige Dateien herunter, aber es gab keine Verbindung. \
         Prüfe dein Internet und versuche es noch einmal.",
    ),
    (
        &["bad exe format", "not a valid win32 application"],
        "Die Datei ist kein gültiges Windows-Programm oder wurde nicht vollständig heruntergeladen. \
         Lade sie am besten noch einmal herunter.",
    ),
    (
        &["vk_error_incompatible_driver", "failed to create vulkan instance", "vk_error_initialization_failed"],
        "Der Grafiktreiber konnte nicht genutzt werden. Nach einem Systemupdate hilft oft ein Neustart.",
    ),
];

const ANTI_CHEAT: &[(&str, &str)] = &[("easyanticheat", "Easy Anti-Cheat"), ("battleye", "BattlEye")];

fn anti_cheat(exe: &Path) -> Option<&'static str> {
    std::fs::read_dir(exe.parent()?).ok()?.flatten().find_map(|e| {
        let name = e.file_name().to_string_lossy().to_lowercase();
        ANTI_CHEAT.iter().find(|(dir, _)| name.starts_with(dir)).map(|(_, label)| *label)
    })
}

/// Erklärung für einen Start, der sofort fehlgeschlagen ist.
pub fn failure(log: &str, exe: &Path) -> String {
    let log = log.to_lowercase();
    if let Some((_, text)) = KNOWN.iter().find(|(needles, _)| needles.iter().any(|n| log.contains(n))) {
        return text.to_string();
    }
    if let Some(name) = anti_cheat(exe) {
        return format!(
            "Dieses Spiel nutzt {name}. Ob es unter Linux läuft, entscheidet der Hersteller. \
             Auf areweanticheatyet.com kannst du nachsehen, ob dein Spiel freigegeben ist."
        );
    }
    "Das Programm hat sich sofort wieder beendet. Das Protokoll enthält die technischen Details.".into()
}

/// Was passiert gerade? Letzter erkennbarer Schritt aus dem bisherigen Log.
pub fn progress(log: &str) -> Option<&'static str> {
    const STEPS: &[(&str, &str)] = &[
        ("downloading", "Benötigte Dateien werden geladen. Das passiert nur beim ersten Mal."),
        ("upgrading prefix", "Das Spiel wird an die neue Version angepasst …"),
        ("executable is", "Programm wird geöffnet …"),
    ];
    let log = log.to_lowercase();
    STEPS
        .iter()
        .filter_map(|(needle, text)| log.rfind(needle).map(|pos| (pos, *text)))
        .max_by_key(|(pos, _)| *pos)
        .map(|(_, text)| text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn explains_known_problems() {
        let exe = Path::new("/nirgendwo/spiel.exe");
        assert!(failure("OSError: [Errno 28] No space left on device", exe).contains("Festplatte ist voll"));
        assert!(failure("irgendwas", exe).contains("sofort wieder beendet"));
    }

    #[test]
    fn latest_step_wins() {
        assert_eq!(progress(""), None);
        let log = "Proton: Upgrading prefix from A to B\nProton: Executable is a unix path";
        assert_eq!(progress(log), Some("Programm wird geöffnet …"));
    }
}
