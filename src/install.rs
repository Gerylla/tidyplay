//! Erkennt nach einem Installer automatisch das installierte Spiel und legt
//! einen Startmenü-Eintrag mit Icon an.
//!
//! Idee: Vor dem Start werden alle .exe im Prefix gemerkt, danach verglichen.
//! Neue .exe werden nach Installationsordner gruppiert; pro Ordner wird die
//! wahrscheinlichste Haupt-exe gewählt (Name ähnlich wie Ordner, möglichst
//! weit oben, dann größte Datei). Hilfsprogramme wie Uninstaller oder
//! Redistributables werden ignoriert.

use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::lang::{pick, t};
use crate::game::{Game, slug};
use crate::{notify, paths, pe};

/// Ordner, die Wine/Proton selbst anlegen – nie ein Spiel.
const SYSTEM_ROOTS: &[&str] = &[
    "common files", "internet explorer", "windows media player", "windows nt",
    "microsoft.net", "microsoft", "steam", "windows defender", "windowspowershell",
    "windows mail", "windows photo viewer", "windows sidebar", "windows portable devices",
];

/// Diese Ordner sind nur "Behälter" – das Spiel liegt eine Ebene tiefer.
const CONTAINERS: &[&str] = &[
    "program files", "program files (x86)", "programdata", "gog games", "games",
    "appdata", "local", "roaming", "locallow", "programs", "documents", "desktop",
];

/// Launcher-Ordner, in denen jedes Spiel einen eigenen Unterordner hat.
const LIBRARIES: &[&str] = &[
    "epic games", "ea games", "origin games", "rockstar games", "ubisoft", "amazon games",
];

/// Teile im Dateinamen, die auf Hilfsprogramme hinweisen.
const JUNK_NAMES: &[&str] = &[
    "unins", "uninst", "setup", "install", "vcredist", "vc_redist", "dxsetup", "dxwebsetup",
    "directx", "dotnet", "ndp4", "crash", "report", "updater", "update", "helper", "prereq",
    "redist", "easyanticheat", "battleye", "be_service", "cefsharp", "subprocess", "quicksfv",
    "physx", "oalinst", "touchup", "register", "activation", "server", "benchmark", "7z", "unrar",
];

/// Ordnernamen im Pfad, unter denen nur Hilfsprogramme liegen.
const JUNK_DIRS: &[&str] = &[
    "_commonredist", "redist", "_redist", "directx", "__installer", "support",
    "prerequisites", "dotnet", "vcredist", "temp", "tmp", "easyanticheat", "battleye",
    // Sicherungskopien, die Installer für Reparatur und Deinstallation anlegen
    "advanced installer", "package cache", "downloaded installations",
    "installshield installation information",
];

fn lower(s: &std::ffi::OsStr) -> String {
    s.to_string_lossy().to_lowercase()
}

/// Alle .exe im Prefix (ohne den Windows-Systemordner).
pub fn snapshot(prefix: &Path) -> HashSet<PathBuf> {
    let mut out = HashSet::new();
    walk(&prefix.join("drive_c"), 0, &mut out);
    out
}

fn walk(dir: &Path, depth: usize, out: &mut HashSet<PathBuf>) {
    if depth > 8 {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else { return };
    for e in entries.flatten() {
        let Ok(ft) = e.file_type() else { continue };
        let path = e.path();
        if ft.is_dir() {
            if depth == 0 && lower(&e.file_name()) == "windows" {
                continue;
            }
            walk(&path, depth + 1, out);
        } else if ft.is_file() && path.extension().map(lower).as_deref() == Some("exe") {
            out.insert(path);
        }
    }
}

fn is_junk(rel: &Path) -> bool {
    let stem = rel.file_stem().map(lower).unwrap_or_default();
    if JUNK_NAMES.iter().any(|j| stem.contains(j)) {
        return true;
    }
    rel.parent()
        .map(|p| p.components().any(|c| JUNK_DIRS.contains(&lower(c.as_os_str()).as_str())))
        .unwrap_or(false)
}

/// Installationsordner einer exe relativ zu drive_c, z.B.
/// "Program Files (x86)/GOG Galaxy/Games/Witcher 3/bin/x64/witcher3.exe" -> "Witcher 3"
fn install_root(rel: &Path) -> Option<String> {
    let comps: Vec<String> =
        rel.components().map(|c| c.as_os_str().to_string_lossy().into_owned()).collect();
    let last = comps.len().checked_sub(1)?;
    let mut i = 0;
    while i < last {
        let c = comps[i].to_lowercase();
        if c == "users" {
            i += 2; // users/<name>
        } else if CONTAINERS.contains(&c.as_str()) {
            i += 1;
        } else {
            break;
        }
    }
    // Spielebibliotheken von Launchern: das Spiel liegt eine bzw. zwei Ebenen tiefer.
    //   Epic Games/<Spiel>, GOG Galaxy/Games/<Spiel>, Steam/steamapps/common/<Spiel> …
    let mut launcher_name: Option<String> = None;
    while i + 1 < last {
        let here = comps[i].to_lowercase();
        let next = comps[i + 1].to_lowercase();
        if next == "games" && i + 2 < last {
            i += 2;
        } else if next == "steamapps" && i + 3 < last && comps[i + 2].eq_ignore_ascii_case("common") {
            i += 3;
        } else if LIBRARIES.contains(&here.as_str()) {
            launcher_name = Some(comps[i].clone());
            i += 1;
            continue;
        } else {
            break;
        }
        launcher_name = None;
    }
    let root = if i < last {
        match &launcher_name {
            // "Epic Games/Launcher/…" -> "Epic Games Launcher"
            Some(lib) if comps[i].eq_ignore_ascii_case("launcher") => format!("{lib} Launcher"),
            _ => comps[i].clone(),
        }
    } else {
        Path::new(&comps[last]).file_stem()?.to_string_lossy().into_owned()
    };
    (!SYSTEM_ROOTS.contains(&root.to_lowercase().as_str())).then_some(root)
}

/// Viele Programme liegen in "<Hersteller>/<Produkt>/…". Enthält der gefundene Ordner
/// nur einen einzigen Unterordner, ist dessen Name der bessere.
fn product_dir(root: &str, main: &Path) -> String {
    let Some(vendor) = main.ancestors().skip(1).find(|d| d.file_name().is_some_and(|n| n.to_string_lossy() == root)) else {
        return root.to_string();
    };
    let entries: Vec<PathBuf> =
        fs::read_dir(vendor).map(|it| it.flatten().map(|e| e.path()).collect()).unwrap_or_default();
    match entries.as_slice() {
        [only] if only.is_dir() && main.starts_with(only) => {
            let name = only.file_name().unwrap_or_default().to_string_lossy().into_owned();
            let generic = ["bin", "bin64", "binaries", "x64", "x86", "win32", "win64", "app", "game"];
            if generic.contains(&name.to_lowercase().as_str()) { root.to_string() } else { name }
        }
        _ => root.to_string(),
    }
}

fn normalize(s: &str) -> String {
    s.chars().filter(|c| c.is_ascii_alphanumeric()).map(|c| c.to_ascii_lowercase()).collect()
}

/// Wie gut passt der exe-Name zum Ordnernamen? (0 = gar nicht, 2 = sehr gut)
fn similarity(stem: &str, root: &str) -> u8 {
    let (s, r) = (normalize(stem), normalize(root));
    if s.is_empty() || r.is_empty() {
        return 0;
    }
    if r.contains(&s) || s.contains(&r) {
        2
    } else if s.len() >= 4 && r.len() >= 4 && s[..4] == r[..4] {
        1
    } else {
        0
    }
}

fn pick_main(root: &str, candidates: &[PathBuf], drive_c: &Path) -> Option<PathBuf> {
    candidates
        .iter()
        .max_by_key(|p| {
            let stem = p.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
            let depth = p.strip_prefix(drive_c).map(|r| r.components().count()).unwrap_or(99);
            let size = p.metadata().map(|m| m.len()).unwrap_or(0);
            (similarity(&stem, root), std::cmp::Reverse(depth), size)
        })
        .cloned()
}

/// Nach einem Lauf: neue Spiele erkennen und eintragen.
pub fn register_new(game: &Game, before: &HashSet<PathBuf>) {
    let drive_c = game.prefix.join("drive_c");
    let after = snapshot(&game.prefix);

    let mut groups: BTreeMap<String, Vec<PathBuf>> = BTreeMap::new();
    for exe in after.difference(before) {
        let Ok(rel) = exe.strip_prefix(&drive_c) else { continue };
        if is_junk(rel) {
            continue;
        }
        if let Some(root) = install_root(rel) {
            groups.entry(root).or_default().push(exe.clone());
        }
    }

    for (root, candidates) in groups.into_iter().take(5) {
        let Some(main) = pick_main(&root, &candidates, &drive_c) else { continue };
        let root = product_dir(&root, &main);
        if entry_path(&game.id, &root).exists() {
            continue; // Update eines bekannten Spiels – nichts zu tun
        }
        match create_entry(&game.id, &root, &main) {
            Ok(_) => notify::info(
                pick("Installation fertig", "Installation finished"),
                &t!("„{root}“ ist jetzt im Startmenü.", "“{root}” is now in the start menu."),
            ),
            Err(e) => notify::warn(pick("Startmenü-Eintrag fehlgeschlagen", "Could not create start menu entry"), &e.to_string()),
        }
    }
}

pub fn entry_path(game_id: &str, root: &str) -> PathBuf {
    paths::applications().join(format!("tidyplay-{game_id}--{}.desktop", slug(root)))
}

/// Ist das ein Installer? Dann gibt es nach dem Lauf nichts Eigenes einzutragen.
pub fn looks_like_installer(exe: &Path) -> bool {
    let stem = exe.file_stem().map(lower).unwrap_or_default();
    ["setup", "install", "unins"].iter().any(|j| stem.contains(j))
        || exe.extension().map(lower).as_deref() == Some("msi")
}

/// Das Startmenü sucht sich daraus selbst die Systemsprache aus.
const COMMENT: &str = "Comment=Windows program (started with tidyplay)\nComment[de]=Windows-Programm (gestartet über tidyplay)";
const UNINSTALL: &str = "Name=Uninstall …\nName[de]=Deinstallieren …";
/// Einträge bis 0.3: nur deutsch bzw. für andere Sprachen falsch herum.
const OUTDATED: &[(&str, &str)] = &[
    ("Comment=Windows-Spiel (gestartet über tidyplay)", COMMENT),
    ("Name=Deinstallieren …\nName[en]=Uninstall …", UNINSTALL),
];

/// Legt einen .desktop-Eintrag an, der das Spiel über tidyplay startet.
pub fn create_entry(game_id: &str, name: &str, exe: &Path) -> io::Result<PathBuf> {
    let tidyplay = installed_binary();
    let icon = pe::extract_icon(exe, &paths::icons().join(format!("{game_id}--{}", slug(name))))
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_else(|| "applications-games".into());
    let workdir = exe.parent().unwrap_or(Path::new("/"));

    let content = format!(
        "[Desktop Entry]\n\
         Type=Application\n\
         Name={name}\n\
         {COMMENT}\n\
         Exec={tidyplay} run {exe}\n\
         Path={path}\n\
         Icon={icon}\n\
         Categories=Game;\n\
         Terminal=false\n\
         X-Tidyplay-Id={game_id}\n\
         {actions}",
        actions = uninstall_action(&tidyplay, game_id),
        name = escape_value(name),
        tidyplay = exec_arg(&tidyplay.to_string_lossy()),
        exe = exec_arg(&exe.to_string_lossy()),
        path = escape_value(&workdir.to_string_lossy()),
        icon = escape_value(&icon),
    );

    fs::create_dir_all(paths::applications())?;
    let path = entry_path(game_id, name);
    fs::write(&path, content)?;
    refresh_desktop_database();
    Ok(path)
}

/// "Deinstallieren" im Rechtsklick-Menü des Startmenü-Eintrags.
fn uninstall_action(tidyplay: &Path, game_id: &str) -> String {
    format!(
        "Actions=uninstall;\n\
         \n\
         [Desktop Action uninstall]\n\
         {UNINSTALL}\n\
         Icon=edit-delete\n\
         Exec={} uninstall {}\n",
        exec_arg(&tidyplay.to_string_lossy()),
        exec_arg(game_id),
    )
}

/// Bringt Einträge älterer tidyplay-Versionen auf Stand: "Deinstallieren" und beide
/// Sprachen. Alles andere darin bleibt, wie es ist. Gibt die Anzahl der geänderten Einträge zurück.
pub fn upgrade_entries() -> usize {
    let tidyplay = installed_binary();
    let Ok(entries) = fs::read_dir(paths::applications()) else { return 0 };
    let mut changed = 0;
    for path in entries.flatten().map(|e| e.path()) {
        let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        if !name.starts_with("tidyplay-") || !name.ends_with(".desktop") {
            continue;
        }
        let Ok(text) = fs::read_to_string(&path) else { continue };
        let Some(id) = text.lines().find_map(|l| l.strip_prefix("X-Tidyplay-Id=")) else { continue };
        let mut updated = OUTDATED.iter().fold(text.clone(), |t, (old, new)| t.replace(old, new));
        // Eigene Abschnitte des Nutzers nicht durcheinanderbringen
        if !text.contains("\nActions=") && !text.contains("\n[") {
            updated = format!("{}\n{}", updated.trim_end(), uninstall_action(&tidyplay, id));
        }
        if updated != text && fs::write(&path, updated).is_ok() {
            changed += 1;
        }
    }
    changed
}

/// Pfad zu tidyplay, der auch später noch stimmt (nach `tidyplay setup`: ~/.local/bin/tidyplay).
pub fn installed_binary() -> PathBuf {
    let stable = crate::setup::install_location();
    if stable.is_file() {
        stable
    } else {
        std::env::current_exe().unwrap_or_else(|_| PathBuf::from("tidyplay"))
    }
}

/// Escaping für normale .desktop-Werte.
fn escape_value(s: &str) -> String {
    s.replace('\\', "\\\\").replace('\n', " ").replace('\r', "")
}

/// Ein Argument in der Exec-Zeile: in Anführungszeichen, Sonderzeichen escaped,
/// danach zusätzlich das allgemeine Werte-Escaping (laut freedesktop-Spezifikation).
fn exec_arg(s: &str) -> String {
    let mut quoted = String::from("\"");
    for c in s.chars() {
        match c {
            '"' | '`' | '$' | '\\' => {
                quoted.push('\\');
                quoted.push(c);
            }
            '%' => quoted.push_str("%%"),
            _ => quoted.push(c),
        }
    }
    quoted.push('"');
    escape_value(&quoted)
}

pub fn refresh_desktop_database() {
    if paths::which("update-desktop-database").is_some() {
        let _ = std::process::Command::new("update-desktop-database")
            .arg(paths::applications())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status();
    }
}

/// Icon eines Spiels: erst das des passenden Startmenü-Eintrags, sonst irgendeines
/// aus demselben Prefix.
pub fn icon_of(game: &Game) -> Option<PathBuf> {
    let exe = exec_arg(&game.exe.to_string_lossy());
    let mut fallback = None;
    for entry in entries_of(&game.id) {
        let text = fs::read_to_string(entry).unwrap_or_default();
        let Some(icon) = text.lines().find_map(|l| l.strip_prefix("Icon=")).map(PathBuf::from) else { continue };
        if !icon.is_file() {
            continue;
        }
        if text.contains(&exe) {
            return Some(icon);
        }
        fallback.get_or_insert(icon);
    }
    fallback
}

/// Icon eines Spiels, das gerade aus einem Launcher läuft. Wird nur einmal extrahiert.
pub fn running_icon(game_id: &str, exe: &Path) -> Option<PathBuf> {
    let stem = paths::icons().join(format!("{game_id}--laufend-{}", slug(&exe.file_stem()?.to_string_lossy())));
    ["png", "ico"]
        .iter()
        .map(|ext| stem.with_extension(ext))
        .find(|p| p.is_file())
        .or_else(|| pe::extract_icon(exe, &stem))
}

/// Alle Startmenü-Einträge eines Prefix.
pub fn entries_of(game_id: &str) -> Vec<PathBuf> {
    let prefix = format!("tidyplay-{game_id}--");
    fs::read_dir(paths::applications())
        .map(|it| {
            it.flatten()
                .map(|e| e.path())
                .filter(|p| p.file_name().map(|n| n.to_string_lossy().starts_with(&prefix)).unwrap_or(false))
                .collect()
        })
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_install_root() {
        let r = |s: &str| install_root(Path::new(s));
        assert_eq!(r("Program Files (x86)/GOG Galaxy/Games/Witcher 3/bin/x64/witcher3.exe").as_deref(), Some("Witcher 3"));
        assert_eq!(r("Program Files (x86)/GOG Galaxy/GalaxyClient.exe").as_deref(), Some("GOG Galaxy"));
        assert_eq!(r("GOG Games/Witcher 3/bin/x64/witcher3.exe").as_deref(), Some("Witcher 3"));
        assert_eq!(r("Program Files (x86)/Epic Games/Launcher/Portal/Binaries/Win32/EpicGamesLauncher.exe").as_deref(), Some("Epic Games Launcher"));
        assert_eq!(r("Program Files/Epic Games/Fortnite/FortniteGame/Binaries/Win64/f.exe").as_deref(), Some("Fortnite"));
        assert_eq!(r("Program Files (x86)/Ubisoft/Ubisoft Game Launcher/games/Anno 1800/Bin/Win64/Anno1800.exe").as_deref(), Some("Anno 1800"));
        assert_eq!(r("Program Files (x86)/Steam/steamapps/common/Hades/x64/Hades.exe").as_deref(), Some("Hades"));
        assert_eq!(r("users/steamuser/AppData/Local/Programs/Foo/foo.exe").as_deref(), Some("Foo"));
        assert_eq!(r("Program Files/Common Files/x.exe"), None);
        assert_eq!(r("Program Files/game.exe").as_deref(), Some("game"));
    }

    #[test]
    fn filters_junk() {
        assert!(is_junk(Path::new("Game/unins000.exe")));
        assert!(is_junk(Path::new("Game/_CommonRedist/vcredist/x.exe")));
        assert!(is_junk(Path::new("Game/UnityCrashHandler64.exe")));
        assert!(!is_junk(Path::new("Witcher 3/bin/x64/witcher3.exe")));
        assert!(is_junk(Path::new("ProgramData/Caphyon/Advanced Installer/{B4F2}/TINspire.exe")));
    }

    #[test]
    fn prefers_product_over_vendor() {
        let base = std::env::temp_dir().join(format!("tidyplay-test-{}", std::process::id()));
        let exe = base.join("TI Education/TI-Nspire CX/TI-Nspire CX.exe");
        fs::create_dir_all(exe.parent().unwrap()).unwrap();
        fs::write(&exe, "").unwrap();
        assert_eq!(product_dir("TI Education", &exe), "TI-Nspire CX");
        fs::create_dir(base.join("TI Education/Anderes")).unwrap();
        assert_eq!(product_dir("TI Education", &exe), "TI Education");
        fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn picks_matching_exe() {
        assert_eq!(similarity("witcher3", "The Witcher 3 Wild Hunt"), 2);
        assert_eq!(similarity("REDprelauncher", "The Witcher 3 Wild Hunt"), 0);
    }

    #[test]
    fn exec_escaping() {
        assert_eq!(exec_arg("/a b/c$d.exe"), "\"/a b/c\\\\$d.exe\"");
        assert_eq!(exec_arg("/100%.exe"), "\"/100%%.exe\"");
    }
}
