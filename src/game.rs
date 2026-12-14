//! Ordnet eine .exe einem Spiel und damit einem eigenen Prefix zu.
//!
//! Regeln:
//! * Liegt die .exe schon in einem tidyplay-Prefix (z.B. nach einer Installation),
//!   gehört sie zu genau diesem Prefix – Installer und Spiel teilen sich ihn.
//! * Sonst bestimmt der Ordner des Spiels die ID. Mehrere .exe im selben
//!   Spielordner (Launcher + Spiel) teilen sich damit ebenfalls einen Prefix.
//! * Liegt die .exe lose in Downloads/Desktop/Home, zählt die Datei selbst.

use std::io;
use std::path::{Path, PathBuf};

use crate::lang::t;
use crate::paths;

#[derive(Debug, Clone)]
pub struct Game {
    pub id: String,
    pub exe: PathBuf,
    pub prefix: PathBuf,
    /// Anzeigename für Benachrichtigungen.
    pub name: String,
}

pub fn not_found(id: &str) -> String {
    t!("Kein Spiel „{id}“ gefunden. `tidyplay list` zeigt alle IDs.", "No game “{id}” found. `tidyplay list` shows all IDs.")
}

impl Game {
    pub fn resolve(exe: &Path) -> io::Result<Game> {
        let exe = exe.canonicalize().map_err(|e| {
            io::Error::new(e.kind(), t!("{} nicht gefunden: {e}", "{} not found: {e}", exe.display()))
        })?;
        if !exe.is_file() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                t!("{} ist keine Datei", "{} is not a file", exe.display()),
            ));
        }

        let stem = exe
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| "spiel".into());

        // 1. Schon in einem tidyplay-Prefix?
        let prefixes = paths::prefixes();
        if let Ok(rel) = exe.strip_prefix(&prefixes)
            && let Some(id) = rel.components().next()
        {
            let id = id.as_os_str().to_string_lossy().into_owned();
            return Ok(Game {
                prefix: prefixes.join(&id),
                name: pretty_name(&exe, &stem),
                id,
                exe,
            });
        }

        // 2./3. Spielordner oder lose Datei
        let parent = exe.parent().unwrap_or(Path::new("/")).to_path_buf();
        let (key, label): (PathBuf, String) = if is_loose_location(&parent) {
            (exe.clone(), stem.clone())
        } else {
            let label = parent
                .file_name()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_else(|| stem.clone());
            (parent, label)
        };

        let id = format!("{}-{:08x}", slug(&label), fnv1a(key.as_os_str().as_encoded_bytes()) as u32);
        Ok(Game {
            prefix: prefixes.join(&id),
            name: pretty_name(&exe, &stem),
            id,
            exe,
        })
    }

    /// Wie `resolve`, aber im Prefix eines vorhandenen Spiels (Patches, DLCs).
    pub fn resolve_in(exe: &Path, id: &str) -> io::Result<Game> {
        let prefix = paths::prefixes().join(id);
        if !paths::is_safe_id(id) || !prefix.is_dir() {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                not_found(id),
            ));
        }
        Ok(Game { id: id.to_string(), prefix, ..Game::resolve(exe)? })
    }

    /// Ordner, in dem das Spiel gestartet wird (viele Spiele brauchen das).
    pub fn workdir(&self) -> PathBuf {
        self.exe.parent().map(Path::to_path_buf).unwrap_or_else(|| PathBuf::from("/"))
    }

    pub fn log_path(&self) -> PathBuf {
        paths::logs().join(format!("{}.log", self.id))
    }
}

/// Orte, an denen eine .exe "lose" liegt und kein eigener Spielordner ist.
/// Downloads, Desktop und Co. sagen nichts über das Programm aus, das darin liegt.
pub fn is_loose_location(dir: &Path) -> bool {
    let candidates = [
        dirs::download_dir(),
        dirs::desktop_dir(),
        dirs::home_dir(),
        Some(PathBuf::from("/tmp")),
    ];
    candidates
        .iter()
        .flatten()
        .any(|c| c.canonicalize().map(|c| c == dir).unwrap_or(false))
}

/// Produktname aus der .exe, sonst Dateiname.
fn pretty_name(exe: &Path, stem: &str) -> String {
    crate::pe::product_name(exe).unwrap_or_else(|| stem.to_string())
}

/// "The Witcher 3: Wild Hunt" -> "the-witcher-3-wild-hunt"
pub fn slug(s: &str) -> String {
    let mut out = String::new();
    for ch in s.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
        } else if !out.ends_with('-') && !out.is_empty() {
            out.push('-');
        }
    }
    let out = out.trim_end_matches('-');
    let mut out: String = out.chars().take(40).collect();
    if out.is_empty() {
        out.push_str("spiel");
    }
    out
}

/// Stabiler Hash (anders als std's DefaultHasher garantiert gleich über Versionen).
pub fn fnv1a(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf29ce484222325;
    for b in bytes {
        hash ^= *b as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slug_works() {
        assert_eq!(slug("The Witcher 3: Wild Hunt"), "the-witcher-3-wild-hunt");
        assert_eq!(slug("  ***  "), "spiel");
        assert_eq!(slug("setup_game_1.2"), "setup-game-1-2");
    }

    #[test]
    fn hash_is_stable() {
        assert_eq!(fnv1a(b"abc"), 0xe71fa2190541574b);
    }
}
