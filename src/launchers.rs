//! Eingebautes Wissen über Spiele-Launcher: Dienste, die nach dem Schließen
//! weiterlaufen und das Aufräumen sonst blockieren würden.
//!
//! Hier stehen nur Hilfsdienste, NIE der Launcher selbst – sonst würde er
//! direkt nach dem Start wieder beendet.

use std::path::Path;

struct Launcher {
    /// Ordner unter "Program Files" bzw. "Program Files (x86)".
    dir: &'static str,
    services: &'static [&'static str],
}

const LAUNCHERS: &[Launcher] = &[
    Launcher { dir: "Battle.net", services: &["Agent.exe", "WowVoiceProxy.exe", "BlizzardError.exe"] },
    Launcher { dir: "Epic Games/Launcher", services: &["EpicWebHelper.exe", "EpicOnlineServicesUserHelper.exe"] },
    Launcher { dir: "Electronic Arts/EA Desktop", services: &["EABackgroundService.exe"] },
    Launcher { dir: "Ubisoft/Ubisoft Game Launcher", services: &["UplayWebCore.exe", "UplayService.exe"] },
    Launcher { dir: "GOG Galaxy", services: &["GalaxyClientService.exe", "GalaxyCommunication.exe"] },
];

/// Enthält der Prefix einen Launcher, stecken darin meist noch weitere Spiele.
pub fn has_launcher(prefix: &Path) -> bool {
    !services_in(prefix).is_empty()
}

/// Hilfsdienste aller Launcher, die in diesem Prefix installiert sind.
pub fn services_in(prefix: &Path) -> Vec<String> {
    let drive_c = prefix.join("drive_c");
    LAUNCHERS
        .iter()
        .filter(|l| ["Program Files", "Program Files (x86)"].iter().any(|p| drive_c.join(p).join(l.dir).is_dir()))
        .flat_map(|l| l.services.iter().map(|s| s.to_string()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn never_lists_a_launcher_itself() {
        let clients = ["battle.net.exe", "epicgameslauncher.exe", "eadesktop.exe", "upc.exe", "galaxyclient.exe"];
        for l in LAUNCHERS {
            for s in l.services {
                assert!(!clients.contains(&s.to_lowercase().as_str()), "{s}");
            }
        }
    }
}
