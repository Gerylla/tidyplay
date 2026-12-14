//! Macht aus Proton-Logs Sätze, mit denen man etwas anfangen kann.

use std::path::Path;

use crate::lang::{pick, t};

/// (Suchtext im Log in Kleinbuchstaben, Erklärung deutsch, englisch)
const KNOWN: &[(&[&str], &str, &str)] = &[
    (
        &["no space left on device", "nicht genug speicher", "auf dem gerät ist kein speicherplatz"],
        "Die Festplatte ist voll. Schaffe etwas Platz und versuche es noch einmal.",
        "The disk is full. Free up some space and try again.",
    ),
    (
        &["temporary failure in name resolution", "name or service not known", "network is unreachable", "urlopen error"],
        "Beim ersten Start lädt tidyplay einige Dateien herunter, aber es gab keine Verbindung. \
         Prüfe dein Internet und versuche es noch einmal.",
        "On the first start tidyplay downloads a few files, but there was no connection. \
         Check your internet connection and try again.",
    ),
    (
        &["bad exe format", "not a valid win32 application"],
        "Die Datei ist kein gültiges Windows-Programm oder wurde nicht vollständig heruntergeladen. \
         Lade sie am besten noch einmal herunter.",
        "This file is not a valid Windows program or was not downloaded completely. \
         Try downloading it again.",
    ),
    (
        &["vk_error_incompatible_driver", "failed to create vulkan instance", "vk_error_initialization_failed"],
        "Der Grafiktreiber konnte nicht genutzt werden. Nach einem Systemupdate hilft oft ein Neustart.",
        "The graphics driver could not be used. After a system update, restarting the computer often helps.",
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
    if let Some((_, de, en)) = KNOWN.iter().find(|(needles, ..)| needles.iter().any(|n| log.contains(n))) {
        return pick(de, en).to_string();
    }
    if let Some(name) = anti_cheat(exe) {
        return t!(
            "Dieses Spiel nutzt {name}. Ob es unter Linux läuft, entscheidet der Hersteller. \
             Auf areweanticheatyet.com kannst du nachsehen, ob dein Spiel freigegeben ist.",
            "This game uses {name}. Whether it runs on Linux is up to its developer. \
             You can check areweanticheatyet.com to see if your game is supported."
        );
    }
    t!(
        "Das Programm hat sich sofort wieder beendet. Das Protokoll enthält die technischen Details.",
        "The program closed again right away. The log contains the technical details."
    )
}

/// Was passiert gerade? Letzter erkennbarer Schritt aus dem bisherigen Log.
pub fn progress(log: &str) -> Option<&'static str> {
    const STEPS: &[(&str, &str, &str)] = &[
        ("downloading", "Benötigte Dateien werden geladen. Das passiert nur beim ersten Mal.", "Downloading required files. This only happens the first time."),
        ("upgrading prefix", "Das Programm wird an die neue Version angepasst …", "Updating the program to the new version …"),
        ("executable is", "Programm wird geöffnet …", "Opening the program …"),
    ];
    let log = log.to_lowercase();
    STEPS
        .iter()
        .filter_map(|(needle, de, en)| log.rfind(needle).map(|pos| (pos, pick(de, en))))
        .max_by_key(|(pos, _)| *pos)
        .map(|(_, text)| text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn explains_known_problems() {
        let exe = Path::new("/nirgendwo/spiel.exe");
        assert!(failure("OSError: [Errno 28] No space left on device", exe).contains(pick("Festplatte ist voll", "disk is full")));
        assert!(failure("irgendwas", exe).contains(pick("sofort wieder beendet", "closed again right away")));
    }

    #[test]
    fn latest_step_wins() {
        assert_eq!(progress(""), None);
        let log = "Proton: Upgrading prefix from A to B\nProton: Executable is a unix path";
        assert_eq!(progress(log), Some(pick("Programm wird geöffnet …", "Opening the program …")));
    }
}
