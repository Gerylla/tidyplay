//! Brücke zur optionalen Oberfläche `tidyplay-ui`.
//!
//! tidyplay funktioniert vollständig ohne sie: Fehlt das Programm, liefern alle
//! Funktionen None bzw. tun nichts, und es bleibt bei Benachrichtigungen.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

use crate::lang::pick;
use crate::paths;

fn binary() -> Option<PathBuf> {
    let beside = std::env::current_exe().ok().map(|p| p.with_file_name("tidyplay-ui"));
    beside.filter(|p| p.is_file()).or_else(|| paths::which("tidyplay-ui"))
}

fn has_display() -> bool {
    ["WAYLAND_DISPLAY", "DISPLAY"].iter().any(|v| std::env::var_os(v).is_some_and(|s| !s.is_empty()))
}

fn command(mode: &str) -> Option<Command> {
    if !has_display() {
        return None;
    }
    let mut c = Command::new(binary()?);
    c.arg(mode);
    // Die Oberfläche entscheidet nichts selbst, auch nicht die Sprache.
    c.env("TIDYPLAY_LANG", pick("de", "en"));
    Some(c)
}

/// Ein laufender tidyplay-ui-Prozess: jede Zeile ist ein neuer Status, das Ende der
/// Eingabe beendet ihn. Verschwindet spätestens zusammen mit diesem Objekt.
pub struct Helper(Option<Child>);

impl Helper {
    /// Startfenster.
    pub fn splash(name: &str, id: &str, first_start: bool) -> Self {
        Self::spawn("splash", name, id, |c| {
            if first_start {
                c.arg("--first");
            }
        })
    }

    /// Symbol in der Kontrollleiste, solange das Programm läuft.
    pub fn tray(name: &str, id: &str, icon: Option<&Path>, log: &Path) -> Self {
        Self::spawn("tray", name, id, |c| {
            c.arg("--log").arg(log);
            if let Some(icon) = icon {
                c.arg("--icon").arg(icon);
            }
        })
    }

    fn spawn(mode: &str, name: &str, id: &str, extra: impl FnOnce(&mut Command)) -> Self {
        let Some(mut c) = command(mode) else { return Helper(None) };
        c.args(["--name", name, "--id", id]);
        if let Ok(me) = std::env::current_exe() {
            c.arg("--tidyplay").arg(me);
        }
        extra(&mut c);
        Helper(c.stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().ok())
    }

    pub fn text(&mut self, text: &str) {
        if let Some(stdin) = self.0.as_mut().and_then(|c| c.stdin.as_mut()) {
            let _ = writeln!(stdin, "{text}");
        }
    }

    pub fn is_open(&self) -> bool {
        self.0.is_some()
    }

    pub fn close(&mut self) {
        if let Some(mut child) = self.0.take() {
            drop(child.stdin.take());
            std::thread::spawn(move || child.wait());
        }
    }
}

impl Drop for Helper {
    fn drop(&mut self) {
        self.close();
    }
}

pub enum Choice {
    /// Eigener, neuer Spielordner.
    Own,
    /// Gehört zu einem vorhandenen Spiel (Patch, DLC, Mod-Installer).
    Existing(String),
    Cancel,
}

/// Fragt beim ersten Öffnen einer .exe nach. None = keine Oberfläche da.
pub fn ask(exe: &Path, name: &str, installer: bool, games: &[(String, String)]) -> Option<Choice> {
    let mut c = command("ask")?;
    c.arg("--name").arg(name).arg("--file").arg(exe);
    if installer {
        c.arg("--installer");
    }
    for (id, label) in games {
        c.arg("--game").arg(format!("{id}={label}"));
    }
    let out = c.stderr(Stdio::null()).output().ok()?;
    if !out.status.success() {
        return None;
    }
    let answer = String::from_utf8_lossy(&out.stdout);
    Some(match answer.trim().split_once(' ') {
        Some(("in", id)) => Choice::Existing(id.to_string()),
        _ if answer.trim() == "own" => Choice::Own,
        _ => Choice::Cancel,
    })
}

/// Fragt vor dem Deinstallieren nach. Some(Some(behalten)) = ja, Some(None) = nein,
/// None = keine Oberfläche da.
pub fn confirm_uninstall(name: &str, text: &str) -> Option<Option<bool>> {
    let out = command("uninstall")?.args(["--name", name, "--text", text]).stderr(Stdio::null()).output().ok()?;
    if !out.status.success() {
        return None;
    }
    Some(match String::from_utf8_lossy(&out.stdout).trim() {
        "delete keep" => Some(true),
        "delete" => Some(false),
        _ => None,
    })
}

/// Fehlerfenster; gibt false zurück, wenn es keine Oberfläche gibt.
pub fn error(title: &str, text: &str, log: Option<&Path>) -> bool {
    let Some(mut c) = command("error") else { return false };
    c.args(["--name", title, "--text", text]);
    if let Some(log) = log {
        c.arg("--log").arg(log);
    }
    c.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().is_ok()
}
