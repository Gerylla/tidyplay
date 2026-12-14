//! Einmalige Einrichtung (`tidyplay setup`) und Systemcheck (`tidyplay doctor`).
//!
//! `setup` macht tidyplay "unsichtbar nützlich":
//!   * kopiert sich nach ~/.local/bin/tidyplay
//!   * registriert sich als Standardprogramm für .exe-Dateien
//!     -> Doppelklick im Dateimanager startet Installer und Spiele
//!   * prüft, ob alles Nötige da ist

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::lang::{pick, t};
use crate::{install, paths, proton, runner};

const MIME_TYPES: &[&str] = &[
    "application/x-ms-dos-executable",
    "application/x-msdownload",
    "application/vnd.microsoft.portable-executable",
    "application/x-dosexec",
];

const HANDLER: &str = "tidyplay-open.desktop";
const DESKTOP_FILE: &str = include_str!("../packaging/tidyplay-open.desktop");

fn system_handler() -> PathBuf {
    Path::new("/usr/share/applications").join(HANDLER)
}

/// Reicht schon ein Doppelklick auf eine .exe?
pub fn handles_exe_files() -> bool {
    paths::applications().join(HANDLER).exists() || system_handler().exists()
}

/// Pfad, falls tidyplay aus einem Paket stammt. Dann bleibt es, wo es ist.
fn packaged() -> Option<PathBuf> {
    std::env::current_exe().ok().filter(|p| p.starts_with("/usr"))
}

fn package_manager() -> Option<&'static str> {
    ["pacman", "dnf", "zypper", "apt-get"].into_iter().find(|p| paths::which(p).is_some())
}

/// Befehl zum Nachinstallieren, passend zur Distribution.
fn install_command(manager: Option<&str>, package: &str) -> String {
    let package = match (manager, package) {
        (Some("apt-get"), "libnotify") => "libnotify-bin",
        (Some("zypper"), "libnotify") => "libnotify-tools",
        _ => package,
    };
    match manager {
        Some("pacman") => format!("sudo pacman -S {package}"),
        Some(other) => format!("sudo {other} install {package}"),
        None => t!("Paket „{package}“", "package “{package}”"),
    }
}

/// umu-launcher gibt es nur unter Arch und openSUSE in den üblichen Quellen.
pub fn umu_hint() -> String {
    match package_manager() {
        Some("pacman") => install_command(Some("pacman"), "umu-launcher"),
        _ => "https://github.com/Gerylla/tidyplay#install".into(),
    }
}

pub fn install_location() -> PathBuf {
    packaged().unwrap_or_else(|| {
        dirs::executable_dir()
            .unwrap_or_else(|| dirs::home_dir().unwrap_or_default().join(".local/bin"))
            .join("tidyplay")
    })
}

pub fn setup() -> io::Result<()> {
    println!("{}\n", pick("tidyplay wird eingerichtet …", "Setting up tidyplay …"));

    // 1. Sich selbst an einen festen Ort kopieren
    let target = install_location();
    let current = std::env::current_exe()?;
    if current.canonicalize().ok() != target.canonicalize().ok() {
        fs::create_dir_all(target.parent().unwrap())?;
        // Erst daneben schreiben, dann umbenennen – klappt auch, wenn tidyplay gerade läuft.
        let tmp = target.with_extension("new");
        fs::copy(&current, &tmp)?;
        fs::rename(&tmp, &target)?;
        println!("  ✔ {}", t!("installiert nach {}", "installed to {}", target.display()));
    } else {
        println!("  ✔ {}", t!("liegt bereits in {}", "already in {}", target.display()));
    }

    // Optionale Oberfläche, falls mitgebaut
    let ui = current.with_file_name("tidyplay-ui");
    let ui_target = target.with_file_name("tidyplay-ui");
    if ui.is_file() && ui.canonicalize().ok() != ui_target.canonicalize().ok() {
        let tmp = ui_target.with_extension("new");
        fs::copy(&ui, &tmp)?;
        fs::rename(&tmp, &ui_target)?;
        println!("  ✔ {}", t!("Oberfläche installiert nach {}", "windows and tray icon installed to {}", ui_target.display()));
    }

    // umu-run aus dem fertigen Archiv (ein eigenes im System hat trotzdem Vorrang)
    let umu = current.with_file_name("umu-run");
    if umu.is_file() && current.canonicalize().ok() != target.canonicalize().ok() {
        fs::create_dir_all(paths::data())?;
        let tmp = paths::bundled_umu().with_extension("new");
        fs::copy(&umu, &tmp)?;
        fs::rename(&tmp, paths::bundled_umu())?;
    }

    // 2. Als Standardprogramm für .exe registrieren. Ein Paket bringt den Eintrag schon mit.
    fs::create_dir_all(paths::applications())?;
    let handler = paths::applications().join(HANDLER);
    if packaged().is_some() && system_handler().is_file() {
        let _ = fs::remove_file(handler);
    } else {
        let exe = target.to_string_lossy().replace('\\', "\\\\").replace('"', "\\\"");
        fs::write(handler, DESKTOP_FILE.replace("Exec=tidyplay ", &format!("Exec=\"{exe}\" ")))?;
    }
    install::refresh_desktop_database();

    if paths::which("xdg-mime").is_some() {
        let ok = Command::new("xdg-mime")
            .arg("default")
            .arg(HANDLER)
            .args(MIME_TYPES)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        if ok {
            println!("  ✔ {}", pick("Doppelklick auf .exe startet jetzt tidyplay", "double-clicking an .exe now starts tidyplay"));
        } else {
            println!(
                "  ⚠ {}",
                pick(
                    "Konnte tidyplay nicht als Standard für .exe setzen (xdg-mime meldete einen Fehler)",
                    "could not make tidyplay the default for .exe files (xdg-mime reported an error)",
                )
            );
        }
    } else {
        println!(
            "  ⚠ {}",
            pick(
                "xdg-mime fehlt – Doppelklick-Zuordnung bitte im Dateimanager setzen",
                "xdg-mime is missing – please set the default program for .exe files in your file manager",
            )
        );
    }

    for dir in [paths::prefixes(), paths::logs(), paths::game_configs(), paths::icons()] {
        fs::create_dir_all(dir)?;
    }

    let upgraded = install::upgrade_entries();
    if upgraded > 0 {
        install::refresh_desktop_database();
        println!("  ✔ {}", t!("{upgraded} Startmenü-Einträge aktualisiert", "{upgraded} start menu entries updated"));
    }

    println!();
    doctor();

    let in_path = std::env::var_os("PATH")
        .map(|p| std::env::split_paths(&p).any(|d| Some(d.as_path()) == target.parent()))
        .unwrap_or(false);
    if !in_path {
        println!(
            "\n{}",
            t!(
                "Hinweis: {} ist nicht im PATH. Für das Terminal z.B. in ~/.bashrc bzw. config.fish ergänzen.\n\
                 Doppelklick und Startmenü funktionieren auch ohne.",
                "Note: {} is not in your PATH. To use tidyplay in the terminal, add it in ~/.bashrc or config.fish.\n\
                 Double-clicking and the start menu work without it.",
                target.parent().unwrap().display()
            )
        );
    }
    Ok(())
}

fn check(ok: bool, good: &str, bad: &str) -> bool {
    if ok {
        println!("  ✔ {good}");
    } else {
        println!("  ✖ {bad}");
    }
    ok
}

fn hint(ok: bool, good: &str, bad: &str) {
    if ok {
        println!("  ✔ {good}");
    } else {
        println!("  · {bad}");
    }
}

/// Prüft das System und erklärt, was fehlt. Gibt `true` zurück, wenn Spiele starten können.
pub fn doctor() -> bool {
    let install = |package: &str| install_command(package_manager(), package);
    println!("{}:", pick("Systemcheck", "System check"));
    let umu = check(
        paths::umu_run().is_some(),
        pick("umu-launcher gefunden", "umu-launcher found"),
        &t!("umu-launcher fehlt → {}", "umu-launcher is missing → {}", umu_hint()),
    );
    check(
        runner::scope_available(),
        pick("systemd-Scopes verfügbar – Reste werden garantiert aufgeräumt", "systemd scopes available – leftovers are guaranteed to be cleaned up"),
        pick("systemd --user nicht nutzbar – Fallback-Aufräumen (weniger gründlich)", "systemd --user not usable – using fallback cleanup (less thorough)"),
    );
    check(
        Path::new("/sys/fs/cgroup/cgroup.controllers").exists(),
        pick("cgroup v2 aktiv – RAM wird exakt gemessen", "cgroup v2 active – memory is measured exactly"),
        pick("kein cgroup v2 – RAM-Messung nur geschätzt", "no cgroup v2 – memory use is only estimated"),
    );

    match proton::resolve(None) {
        Some(p) => println!("  ✔ Proton: {}", Path::new(&p).file_name().unwrap_or_default().to_string_lossy()),
        None => println!("  ✔ Proton: UMU-Proton ({})", pick("wird beim ersten Start automatisch geladen", "downloaded automatically on first start")),
    }

    hint(
        Path::new("/dev/ntsync").exists(),
        pick("NTSync verfügbar – wird automatisch genutzt", "NTSync available – used automatically"),
        pick("NTSync nicht verfügbar (optional, braucht Kernel ≥ 6.14 und das Modul ntsync)", "NTSync not available (optional, needs kernel ≥ 6.14 and the ntsync module)"),
    );
    hint(
        paths::which("gamemoderun").is_some(),
        pick("GameMode gefunden – wird automatisch genutzt", "GameMode found – used automatically"),
        &t!("GameMode nicht installiert (optional: {})", "GameMode not installed (optional: {})", install("gamemode")),
    );
    hint(
        paths::which("mangohud").is_some(),
        pick("MangoHud gefunden – per Einstellung zuschaltbar", "MangoHud found – can be enabled in the settings"),
        &t!("MangoHud nicht installiert (optional: {})", "MangoHud not installed (optional: {})", install("mangohud")),
    );
    hint(
        paths::which("notify-send").is_some(),
        pick("Desktop-Benachrichtigungen aktiv", "desktop notifications active"),
        &t!("notify-send fehlt – keine Benachrichtigungen (optional: {})", "notify-send is missing – no notifications (optional: {})", install("libnotify")),
    );
    umu
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_the_right_package() {
        assert_eq!(install_command(Some("pacman"), "libnotify"), "sudo pacman -S libnotify");
        assert_eq!(install_command(Some("dnf"), "gamemode"), "sudo dnf install gamemode");
        assert_eq!(install_command(Some("apt-get"), "libnotify"), "sudo apt-get install libnotify-bin");
        assert!(install_command(None, "gamemode").contains("gamemode"));
    }

    #[test]
    fn desktop_file_fits() {
        assert!(DESKTOP_FILE.contains("\nExec=tidyplay open %f\n"));
        assert!(MIME_TYPES.iter().all(|m| DESKTOP_FILE.contains(&format!("{m};"))));
    }
}
