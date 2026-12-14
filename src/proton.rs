//! Findet automatisch eine passende Proton-Version.
//!
//! Reihenfolge ohne Einstellung:
//!   1. proton-cachyos (bevorzugt die -slr-Variante)
//!   2. neuestes GE-Proton, das schon installiert ist
//!   3. nichts setzen -> umu lädt selbst UMU-Proton (Valves Proton)

use std::path::{Path, PathBuf};

use crate::lang::{pick, t};

pub fn search_dirs() -> Vec<PathBuf> {
    let mut dirs = vec![PathBuf::from("/usr/share/steam/compatibilitytools.d")];
    if let Some(home) = dirs::home_dir() {
        dirs.push(home.join(".steam/root/compatibilitytools.d"));
        dirs.push(home.join(".local/share/Steam/compatibilitytools.d"));
        dirs.push(home.join(".steam/steam/compatibilitytools.d"));
    }
    dirs
}

/// Alle installierten Proton-Versionen (Ordner mit einem `proton`-Skript).
pub fn installed() -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = search_dirs()
        .iter()
        .filter_map(|d| std::fs::read_dir(d).ok())
        .flat_map(|entries| entries.flatten().map(|e| e.path()))
        .filter(|p| p.join("proton").is_file())
        .collect();
    found.sort();
    found.dedup_by(|a, b| a.canonicalize().ok() == b.canonicalize().ok());
    found
}

fn name_of(p: &Path) -> String {
    p.file_name().map(|s| s.to_string_lossy().to_lowercase()).unwrap_or_default()
}

/// Wert für PROTONPATH, oder None = umu entscheidet (UMU-Proton).
pub fn resolve(setting: Option<&str>) -> Option<String> {
    match setting {
        Some(s) if s.eq_ignore_ascii_case("umu-proton") || s.is_empty() => None,
        Some(s) if s.eq_ignore_ascii_case("ge-proton") => Some("GE-Proton".into()),
        Some(s) => {
            let as_path = PathBuf::from(s);
            if as_path.join("proton").is_file() {
                return Some(s.to_string());
            }
            if let Some(p) = installed().into_iter().find(|p| name_of(p) == s.to_lowercase()) {
                return Some(p.to_string_lossy().into_owned());
            }
            crate::notify::warn(
                pick("Proton-Version nicht gefunden", "Proton version not found"),
                &t!("„{s}“ ist nicht installiert – nehme die automatische Wahl.", "“{s}” is not installed – using the automatic choice."),
            );
            auto()
        }
        None => auto(),
    }
}

fn auto() -> Option<String> {
    let all = installed();
    let cachy = |slr: bool| {
        all.iter()
            .find(|p| {
                let n = name_of(p);
                n.starts_with("proton-cachyos") && n.contains("slr") == slr
            })
            .cloned()
    };
    let ge = all.iter().filter(|p| name_of(p).starts_with("ge-proton")).max_by(|a, b| {
        version_key(&name_of(a)).cmp(&version_key(&name_of(b)))
    });
    cachy(true)
        .or_else(|| cachy(false))
        .or_else(|| ge.cloned())
        .map(|p| p.to_string_lossy().into_owned())
}

/// "ge-proton10-25" -> [10, 25] für einen sinnvollen Versionsvergleich.
fn version_key(name: &str) -> Vec<u32> {
    name.split(|c: char| !c.is_ascii_digit())
        .filter(|s| !s.is_empty())
        .filter_map(|s| s.parse().ok())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ge_versions_sort_numerically() {
        assert!(version_key("ge-proton10-3") < version_key("ge-proton10-25"));
        assert!(version_key("ge-proton9-27") < version_key("ge-proton10-1"));
    }
}
