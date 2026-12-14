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

use crate::{install, paths, proton, runner};

const MIME_TYPES: &[&str] = &[
    "application/x-ms-dos-executable",
    "application/x-msdownload",
    "application/vnd.microsoft.portable-executable",
    "application/x-dosexec",
];

const HANDLER: &str = "tidyplay-open.desktop";

pub fn install_location() -> PathBuf {
    dirs::executable_dir()
        .unwrap_or_else(|| dirs::home_dir().unwrap_or_default().join(".local/bin"))
        .join("tidyplay")
}

pub fn setup() -> io::Result<()> {
    println!("tidyplay wird eingerichtet …\n");

    // 1. Sich selbst an einen festen Ort kopieren
    let target = install_location();
    let current = std::env::current_exe()?;
    if current.canonicalize().ok() != target.canonicalize().ok() {
        fs::create_dir_all(target.parent().unwrap())?;
        // Erst daneben schreiben, dann umbenennen – klappt auch, wenn tidyplay gerade läuft.
        let tmp = target.with_extension("new");
        fs::copy(&current, &tmp)?;
        fs::rename(&tmp, &target)?;
        println!("  ✔ installiert nach {}", target.display());
    } else {
        println!("  ✔ liegt bereits in {}", target.display());
    }

    // Optionale Oberfläche, falls mitgebaut
    let ui = current.with_file_name("tidyplay-ui");
    let ui_target = target.with_file_name("tidyplay-ui");
    if ui.is_file() && ui.canonicalize().ok() != ui_target.canonicalize().ok() {
        let tmp = ui_target.with_extension("new");
        fs::copy(&ui, &tmp)?;
        fs::rename(&tmp, &ui_target)?;
        println!("  ✔ Oberfläche installiert nach {}", ui_target.display());
    }

    // 2. Als Standardprogramm für .exe registrieren
    let handler = format!(
        "[Desktop Entry]\n\
         Type=Application\n\
         Name=Windows-Programm starten (tidyplay)\n\
         Comment=Startet Windows-Spiele und -Installer sauber über Proton\n\
         Exec=\"{}\" open %f\n\
         Icon=applications-games\n\
         Terminal=false\n\
         NoDisplay=true\n\
         MimeType={};\n",
        target.to_string_lossy().replace('\\', "\\\\").replace('"', "\\\""),
        MIME_TYPES.join(";"),
    );
    fs::create_dir_all(paths::applications())?;
    fs::write(paths::applications().join(HANDLER), handler)?;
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
            println!("  ✔ Doppelklick auf .exe startet jetzt tidyplay");
        } else {
            println!("  ⚠ Konnte tidyplay nicht als Standard für .exe setzen (xdg-mime meldete einen Fehler)");
        }
    } else {
        println!("  ⚠ xdg-mime fehlt – Doppelklick-Zuordnung bitte im Dateimanager setzen");
    }

    for dir in [paths::prefixes(), paths::logs(), paths::game_configs(), paths::icons()] {
        fs::create_dir_all(dir)?;
    }

    let upgraded = install::upgrade_entries();
    if upgraded > 0 {
        install::refresh_desktop_database();
        println!("  ✔ „Deinstallieren“ bei {upgraded} Startmenü-Einträgen ergänzt");
    }

    println!();
    doctor();

    let in_path = std::env::var_os("PATH")
        .map(|p| std::env::split_paths(&p).any(|d| Some(d.as_path()) == target.parent()))
        .unwrap_or(false);
    if !in_path {
        println!(
            "\nHinweis: {} ist nicht im PATH. Für das Terminal z.B. in ~/.bashrc bzw. config.fish ergänzen.\n\
             Doppelklick und Startmenü funktionieren auch ohne.",
            target.parent().unwrap().display()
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
    println!("Systemcheck:");
    let umu = check(
        paths::which("umu-run").is_some(),
        "umu-launcher gefunden",
        "umu-launcher fehlt → sudo pacman -S umu-launcher",
    );
    check(
        runner::scope_available(),
        "systemd-Scopes verfügbar – Reste werden garantiert aufgeräumt",
        "systemd --user nicht nutzbar – Fallback-Aufräumen (weniger gründlich)",
    );
    check(
        Path::new("/sys/fs/cgroup/cgroup.controllers").exists(),
        "cgroup v2 aktiv – RAM wird exakt gemessen",
        "kein cgroup v2 – RAM-Messung nur geschätzt",
    );

    match proton::resolve(None) {
        Some(p) => println!("  ✔ Proton: {}", Path::new(&p).file_name().unwrap_or_default().to_string_lossy()),
        None => println!("  ✔ Proton: UMU-Proton (wird beim ersten Start automatisch geladen)"),
    }

    hint(
        Path::new("/dev/ntsync").exists(),
        "NTSync verfügbar – wird automatisch genutzt",
        "NTSync nicht verfügbar (optional, braucht Kernel ≥ 6.14 und das Modul ntsync)",
    );
    hint(
        paths::which("gamemoderun").is_some(),
        "GameMode gefunden – wird automatisch genutzt",
        "GameMode nicht installiert (optional: sudo pacman -S gamemode)",
    );
    hint(
        paths::which("mangohud").is_some(),
        "MangoHud gefunden – per Einstellung zuschaltbar",
        "MangoHud nicht installiert (optional: sudo pacman -S mangohud)",
    );
    hint(
        paths::which("notify-send").is_some(),
        "Desktop-Benachrichtigungen aktiv",
        "notify-send fehlt – keine Benachrichtigungen (optional: sudo pacman -S libnotify)",
    );
    umu
}
