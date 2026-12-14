//! Einstellungen. Alles ist optional – ohne Konfigurationsdatei wählt tidyplay
//! selbst sinnvolle Werte.
//!
//! Reihenfolge (spätere gewinnen):
//!   1. eingebaute Automatik
//!   2. ~/.config/tidyplay/config.toml          (für alle Spiele)
//!   3. ~/.config/tidyplay/games/<spiel-id>.toml (nur dieses Spiel)

use serde::Deserialize;
use std::collections::BTreeMap;
use std::path::Path;

use crate::lang::{pick, t};
use crate::paths;

#[derive(Debug, Default, Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Settings {
    /// Proton-Version: Pfad, Ordnername (z.B. "proton-cachyos") oder "GE-Proton".
    pub proton: Option<String>,
    /// umu-ID für spielspezifische Fixes (z.B. "umu-1091500").
    pub umu_id: Option<String>,
    /// Shop für die Fix-Suche: "egs", "gog", "none" …
    pub store: Option<String>,
    /// Zusätzliche Startparameter für das Spiel.
    pub args: Vec<String>,
    /// Zusätzliche Umgebungsvariablen.
    pub env: BTreeMap<String, String>,
    /// MangoHud-Overlay einblenden.
    pub mangohud: Option<bool>,
    /// Feral GameMode nutzen (Standard: an, wenn installiert).
    pub gamemode: Option<bool>,
    /// NTSync nutzen (Standard: an, wenn der Kernel es kann).
    pub ntsync: Option<bool>,
    /// Weiche RAM-Grenze, z.B. "12G". Darüber wird das Spiel gebremst statt dass das System hängt.
    pub memory_high: Option<String>,
    /// Benachrichtigung mit RAM-Statistik nach Spielende.
    pub notify_on_exit: Option<bool>,
    /// Weitere Prozessnamen, die nach dem Spiel mit aufgeräumt werden dürfen
    /// (z.B. "EpicGamesLaunch" – Launcher, die sonst im Tray weiterlaufen).
    pub cleanup_also: Vec<String>,
    /// Sprache "de" oder "en", nur in config.toml (Standard: wie das System).
    /// Ausgewertet in lang.rs, hier nur aufgeführt, damit der Eintrag erlaubt ist.
    #[allow(dead_code)]
    pub language: Option<String>,
}

impl Settings {
    /// `other` überschreibt alles, was dort gesetzt ist.
    fn merge(mut self, other: Settings) -> Settings {
        if other.proton.is_some() {
            self.proton = other.proton;
        }
        if other.umu_id.is_some() {
            self.umu_id = other.umu_id;
        }
        if other.store.is_some() {
            self.store = other.store;
        }
        if !other.args.is_empty() {
            self.args = other.args;
        }
        self.env.extend(other.env);
        if other.mangohud.is_some() {
            self.mangohud = other.mangohud;
        }
        if other.gamemode.is_some() {
            self.gamemode = other.gamemode;
        }
        if other.ntsync.is_some() {
            self.ntsync = other.ntsync;
        }
        if other.memory_high.is_some() {
            self.memory_high = other.memory_high;
        }
        if other.notify_on_exit.is_some() {
            self.notify_on_exit = other.notify_on_exit;
        }
        self.cleanup_also.extend(other.cleanup_also);
        self
    }

    pub fn use_gamemode(&self) -> bool {
        self.gamemode.unwrap_or(true) && paths::which("gamemoderun").is_some()
    }

    pub fn use_mangohud(&self) -> bool {
        self.mangohud.unwrap_or(false) && paths::which("mangohud").is_some()
    }

    pub fn use_ntsync(&self) -> bool {
        self.ntsync.unwrap_or(true) && Path::new("/dev/ntsync").exists()
    }

    pub fn notify_on_exit(&self) -> bool {
        self.notify_on_exit.unwrap_or(true)
    }
}

fn load_file(path: &Path) -> Settings {
    let Ok(text) = std::fs::read_to_string(path) else {
        return Settings::default();
    };
    match toml::from_str(&text) {
        Ok(s) => s,
        Err(err) => {
            crate::notify::warn(
                pick("Einstellungen fehlerhaft", "Invalid settings"),
                &t!("{} wird ignoriert:\n{err}", "{} is being ignored:\n{err}", path.display()),
            );
            Settings::default()
        }
    }
}

/// Lädt die zusammengeführten Einstellungen für ein Spiel.
pub fn load(game_id: &str) -> Settings {
    let global = load_file(&paths::config().join("config.toml"));
    let game = load_file(&game_config_path(game_id));
    global.merge(game)
}

pub fn game_config_path(game_id: &str) -> std::path::PathBuf {
    paths::game_configs().join(format!("{game_id}.toml"))
}

/// Vorlage für `tidyplay config <spiel>` – alles auskommentiert, also wirkungslos,
/// bis man eine Zeile aktiviert.
pub fn template() -> &'static str {
    pick(TEMPLATE_DE, TEMPLATE_EN)
}

const TEMPLATE_EN: &str = r#"# Settings for this game only.
# Everything is optional – remove the '#' in front of a line to enable it.

# Proton version: folder name, full path or "GE-Proton" (downloads automatically).
# proton = "proton-cachyos"

# umu ID for game-specific fixes (see https://umu.openwinecomponents.org).
# umu_id = "umu-1091500"
# store = "gog"

# Launch options for the game.
# args = ["-skipintro"]

# MangoHud overlay (FPS, frame times, memory).
# mangohud = true

# GameMode / NTSync – on by default when available.
# gamemode = false
# ntsync = false

# Soft memory limit: above it the game is slowed down instead of freezing the PC.
# memory_high = "12G"

# Launchers that should also be closed after the game.
# cleanup_also = ["EpicGamesLaunch"]

# Your own environment variables.
# [env]
# DXVK_HUD = "fps"
"#;

const TEMPLATE_DE: &str = r#"# Einstellungen nur für dieses Spiel.
# Alles ist optional – entferne das '#' vor einer Zeile, um sie zu aktivieren.

# Proton-Version: Ordnername, voller Pfad oder "GE-Proton" (lädt automatisch).
# proton = "proton-cachyos"

# umu-ID für spielspezifische Fixes (siehe https://umu.openwinecomponents.org).
# umu_id = "umu-1091500"
# store = "gog"

# Startparameter für das Spiel.
# args = ["-skipintro"]

# MangoHud-Overlay (FPS, Frametimes, RAM).
# mangohud = true

# GameMode / NTSync – standardmäßig automatisch an, wenn verfügbar.
# gamemode = false
# ntsync = false

# Weiche RAM-Grenze: darüber wird gebremst statt dass der PC einfriert.
# memory_high = "12G"

# Launcher, die nach dem Spiel ebenfalls beendet werden sollen.
# cleanup_also = ["EpicGamesLaunch"]

# Eigene Umgebungsvariablen.
# [env]
# DXVK_HUD = "fps"
"#;
