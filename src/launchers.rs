//! Eingebautes Wissen über Spiele-Launcher: Dienste, die nach dem Schließen
//! weiterlaufen und das Aufräumen sonst blockieren würden.
//!
//! Hier stehen nur Hilfsdienste, NIE der Launcher selbst – sonst würde er
//! direkt nach dem Start wieder beendet.

use std::path::Path;

struct Launcher {
    name: &'static str,
    /// Ordner unter "Program Files" bzw. "Program Files (x86)".
    dir: &'static str,
    /// Der Launcher selbst. Läuft daneben noch etwas, ist das ein Spiel daraus.
    clients: &'static [&'static str],
    services: &'static [&'static str],
}

const LAUNCHERS: &[Launcher] = &[
    Launcher {
        name: "Battle.net",
        dir: "Battle.net",
        clients: &["Battle.net.exe", "Battle.net Launcher.exe"],
        services: &["Agent.exe", "WowVoiceProxy.exe", "BlizzardError.exe"],
    },
    Launcher {
        name: "Epic Games",
        dir: "Epic Games/Launcher",
        clients: &["EpicGamesLauncher.exe"],
        services: &["EpicWebHelper.exe", "EpicOnlineServicesUserHelper.exe"],
    },
    Launcher {
        name: "EA App",
        dir: "Electronic Arts/EA Desktop",
        clients: &["EADesktop.exe", "EALauncher.exe"],
        services: &["EABackgroundService.exe"],
    },
    Launcher {
        name: "Ubisoft Connect",
        dir: "Ubisoft/Ubisoft Game Launcher",
        clients: &["upc.exe", "UbisoftConnect.exe"],
        services: &["UplayWebCore.exe", "UplayService.exe"],
    },
    Launcher {
        name: "GOG Galaxy",
        dir: "GOG Galaxy",
        clients: &["GalaxyClient.exe", "GalaxyClient Helper.exe"],
        services: &["GalaxyClientService.exe", "GalaxyCommunication.exe"],
    },
];

/// Name des Launchers, zu dem dieses Programm gehört.
pub fn name_of_client(program: &str) -> Option<&'static str> {
    LAUNCHERS.iter().find(|l| l.clients.iter().any(|c| c.eq_ignore_ascii_case(program))).map(|l| l.name)
}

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
        for l in LAUNCHERS {
            for s in l.services {
                assert!(name_of_client(s).is_none(), "{s}");
            }
        }
    }
}
