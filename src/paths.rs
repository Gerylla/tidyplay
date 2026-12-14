//! Alle Orte, an denen tidyplay etwas ablegt. Folgt den XDG-Konventionen.

use std::path::{Path, PathBuf};

fn home() -> PathBuf {
    dirs::home_dir().unwrap_or_else(|| PathBuf::from("/tmp"))
}

/// ~/.local/share/tidyplay
pub fn data() -> PathBuf {
    dirs::data_dir().unwrap_or_else(|| home().join(".local/share")).join("tidyplay")
}

/// ~/.config/tidyplay
pub fn config() -> PathBuf {
    dirs::config_dir().unwrap_or_else(|| home().join(".config")).join("tidyplay")
}

/// ~/.local/state/tidyplay
pub fn state() -> PathBuf {
    dirs::state_dir().unwrap_or_else(|| home().join(".local/state")).join("tidyplay")
}

/// Ein Wine-Prefix pro Spiel liegt hier.
pub fn prefixes() -> PathBuf {
    data().join("prefixes")
}

/// Aufgehobene Benutzerordner (Spielstände) deinstallierter Spiele.
pub fn saves() -> PathBuf {
    data().join("saves")
}

/// Ist das eine ID, die genau einen Ordner in `prefixes()` meint? Schützt davor,
/// dass "..", "." oder ein Pfad beim Löschen etwas anderes trifft.
pub fn is_safe_id(id: &str) -> bool {
    !id.is_empty() && !id.starts_with('.') && !id.contains(['/', '\\', '\0'])
}

/// Extrahierte Spiel-Icons.
pub fn icons() -> PathBuf {
    data().join("icons")
}

/// Ein Log pro Spiel (letzter Start).
pub fn logs() -> PathBuf {
    state().join("logs")
}

/// Pro-Spiel-Einstellungen (optional).
pub fn game_configs() -> PathBuf {
    config().join("games")
}

/// ~/.local/share/applications – hier landen Startmenü-Einträge.
pub fn applications() -> PathBuf {
    dirs::data_dir().unwrap_or_else(|| home().join(".local/share")).join("applications")
}

/// Sucht ein Programm im PATH.
pub fn which(name: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path)
        .map(|dir| dir.join(name))
        .find(|p| is_executable(p))
}

fn is_executable(p: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    p.metadata()
        .map(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
        .unwrap_or(false)
}

/// umu-run: das des Systems, sonst das mitgelieferte aus Paket oder Archiv.
pub fn umu_run() -> Option<PathBuf> {
    let beside = std::env::current_exe().ok().map(|p| p.with_file_name("umu-run"));
    which("umu-run").or_else(|| {
        [Some(bundled_umu()), Some("/usr/lib/tidyplay/umu-run".into()), beside].into_iter().flatten().find(|p| p.is_file())
    })
}

/// Hierhin legt `tidyplay setup` das umu-run aus dem Archiv.
pub fn bundled_umu() -> PathBuf {
    data().join("umu-run")
}

/// Lesbare Größenangabe, z.B. "5.3 GB".
pub fn human_bytes(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} B")
    } else {
        format!("{value:.1} {}", UNITS[unit])
    }
}

/// Lesbare Dauer, z.B. "1 h 12 min".
pub fn human_duration(d: std::time::Duration) -> String {
    let secs = d.as_secs();
    match secs {
        0..=59 => format!("{secs} s"),
        60..=3599 => format!("{} min", secs / 60),
        _ => format!("{} h {} min", secs / 3600, (secs % 3600) / 60),
    }
}

/// Gesamtgröße eines Ordners (folgt keinen Symlinks).
pub fn dir_size(path: &Path) -> u64 {
    let Ok(meta) = path.symlink_metadata() else { return 0 };
    if meta.is_file() {
        return meta.len();
    }
    if !meta.is_dir() {
        return 0;
    }
    std::fs::read_dir(path)
        .map(|entries| entries.flatten().map(|e| dir_size(&e.path())).sum())
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_dangerous_ids() {
        for bad in ["", ".", "..", "../x", "a/b", "/etc", ".hidden"] {
            assert!(!is_safe_id(bad), "{bad:?}");
        }
        assert!(is_safe_id("battlenet"));
        assert!(is_safe_id("dnw2setup-ded914fd"));
    }
}
