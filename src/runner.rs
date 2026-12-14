//! Startet ein Spiel und räumt danach garantiert alles ab.
//!
//! Ablauf:
//!   1. Spiel per umu-run in einem eigenen systemd-Scope (= eigene cgroup) starten.
//!      Alles, was das Spiel startet – auch wineserver & Co. – landet darin.
//!   2. Warten, bis der Hauptprozess endet. Startet ein Launcher das eigentliche
//!      Spiel und beendet sich selbst, wird weiter gewartet, solange noch ein
//!      "echter" Prozess läuft.
//!   3. Bleiben nur Wine-/Runtime-Hilfsprozesse übrig, bekommen sie ein paar
//!      Sekunden, sich selbst zu beenden – danach wird die cgroup komplett gekillt.
//!
//! Ohne systemd gibt es einen Fallback über Prozessgruppe + WINEPREFIX-Erkennung.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread::sleep;
use std::time::{Duration, Instant};

use crate::config::Settings;
use crate::game::Game;
use crate::ui::Helper;
use crate::windows::Windows;
use crate::{explain, install, launchers, notify, paths, proton};

/// So lange darf nach dem Spielende nur noch Hintergrund laufen, bevor aufgeräumt wird.
/// Großzügig, weil Updater zwischen zwei Programmen kurze Pausen machen.
const IDLE_LIMIT: Duration = Duration::from_secs(15);

pub struct Report {
    pub exit_code: Option<i32>,
    pub peak_bytes: u64,
    pub cleaned: usize,
    pub duration: Duration,
    pub isolated: bool,
}

/// Hilfsprozesse von Wine, Proton, Steam-Runtime und Crash-Handlern.
/// Prozessnamen sind unter Linux auf 15 Zeichen gekürzt, der Vergleich berücksichtigt das.
const BACKGROUND: &[&str] = &[
    // Wine
    "wineserver", "wine", "wine64", "wine-preloader", "wine64-preloader",
    "services.exe", "winedevice.exe", "explorer.exe", "plugplay.exe", "svchost.exe",
    "rpcss.exe", "conhost.exe", "tabtip.exe", "start.exe", "rundll32.exe",
    "winemenubuilder.exe", "winedbg.exe", "wineboot.exe", "mscorsvw.exe", "xalia.exe",
    "lsass.exe",
    // Proton / Steam-Runtime / umu
    "umu.exe", "steam.exe", "reaper", "pressure-vessel-wrap", "pressure-vessel-adverb", "pv-adverb",
    "pv-bwrap", "bwrap", "srt-bwrap", "steam-runtime-launcher-service",
    "steam-runtime-launch-client", "umu-run", "python3", "python", "gamemoderun", "sh", "bash",
    // Crash-Reporter
    "unitycrashhandler64.exe", "unitycrashhandler32.exe", "crashreportclient.exe",
    "crashpad_handler.exe", "crashpad_handler",
];

fn comm_matches(comm: &str, name: &str) -> bool {
    let name: String = name.to_lowercase().chars().take(15).collect();
    comm == name
}

fn is_background(comm: &str, extra: &[String]) -> bool {
    let comm = comm.to_lowercase();
    BACKGROUND.iter().any(|n| comm_matches(&comm, n))
        || extra.iter().any(|n| comm_matches(&comm, n))
}

/// Dateiname des Programms aus der Befehlszeile. Nötig, weil Chromium-basierte
/// Launcher sich umbenennen: Battle.net.exe heißt dort "CrBrowserMain".
fn program_of(pid: i32) -> String {
    let cmdline = fs::read(format!("/proc/{pid}/cmdline")).unwrap_or_default();
    let first = cmdline.split(|b| *b == 0).next().unwrap_or_default();
    base_name(&String::from_utf8_lossy(first)).to_string()
}

fn base_name(program: &str) -> &str {
    program.rsplit(['/', '\\']).next().unwrap_or(program)
}

/// Alle Prozesse, die wirklich zum Spiel gehören (keine Hilfsdienste).
fn foreground(pids: &[i32], extra: &[String]) -> Vec<i32> {
    pids.iter()
        .copied()
        .filter(|p| {
            let program = program_of(*p);
            !is_background(&comm_of(*p), extra) && !extra.iter().any(|n| n.eq_ignore_ascii_case(&program))
        })
        .collect()
}

fn comm_of(pid: i32) -> String {
    fs::read_to_string(format!("/proc/{pid}/comm"))
        .map(|s| s.trim().to_string())
        .unwrap_or_default()
}

// ---------------------------------------------------------------------------
// Welche Prozesse gehören zum Spiel?
// ---------------------------------------------------------------------------

enum Tracker {
    /// Saubere Variante: eigene cgroup.
    Cgroup(PathBuf),
    /// Fallback: Prozessgruppe + alle Prozesse mit unserem WINEPREFIX.
    Fallback { pgid: i32, prefix: PathBuf },
}

impl Tracker {
    fn pids(&self) -> Vec<i32> {
        match self {
            Tracker::Cgroup(dir) => {
                let mut pids = Vec::new();
                collect_cgroup_pids(dir, &mut pids);
                pids
            }
            Tracker::Fallback { pgid, prefix } => fallback_pids(*pgid, prefix),
        }
    }

    /// Aktueller RAM-Verbrauch aller Spielprozesse.
    fn memory(&self) -> u64 {
        match self {
            Tracker::Cgroup(dir) => read_u64(&dir.join("memory.current")).unwrap_or(0),
            Tracker::Fallback { .. } => self.pids().iter().map(|p| rss_of(*p)).sum(),
        }
    }

    /// Höchster RAM-Verbrauch laut Kernel (nur mit cgroup verfügbar).
    fn kernel_peak(&self) -> u64 {
        match self {
            Tracker::Cgroup(dir) => read_u64(&dir.join("memory.peak")).unwrap_or(0),
            Tracker::Fallback { .. } => 0,
        }
    }

    fn kill_all(&self) {
        if let Tracker::Cgroup(dir) = self {
            // Kernel >= 5.14: tötet die ganze cgroup atomar, inklusive Nachzügler.
            if fs::write(dir.join("cgroup.kill"), "1").is_ok() {
                return;
            }
        }
        for pid in self.pids() {
            unsafe { libc::kill(pid, libc::SIGKILL) };
        }
    }
}

fn collect_cgroup_pids(dir: &Path, out: &mut Vec<i32>) {
    if let Ok(text) = fs::read_to_string(dir.join("cgroup.procs")) {
        out.extend(text.lines().filter_map(|l| l.trim().parse::<i32>().ok()));
    }
    if let Ok(entries) = fs::read_dir(dir) {
        for e in entries.flatten() {
            if e.file_type().map(|t| t.is_dir()).unwrap_or(false) {
                collect_cgroup_pids(&e.path(), out);
            }
        }
    }
}

fn fallback_pids(pgid: i32, prefix: &Path) -> Vec<i32> {
    let me = std::process::id() as i32;
    let needle = format!("WINEPREFIX={}", prefix.display());
    let Ok(entries) = fs::read_dir("/proc") else { return Vec::new() };
    entries
        .flatten()
        .filter_map(|e| e.file_name().to_str()?.parse::<i32>().ok())
        .filter(|&pid| pid != me)
        .filter(|&pid| {
            pgid_of(pid) == Some(pgid)
                || fs::read(format!("/proc/{pid}/environ"))
                    .map(|env| env.split(|b| *b == 0).any(|kv| kv == needle.as_bytes()))
                    .unwrap_or(false)
        })
        .collect()
}

fn pgid_of(pid: i32) -> Option<i32> {
    let stat = fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    // Format: pid (comm) state ppid pgrp ... – comm kann Leerzeichen enthalten.
    let rest = &stat[stat.rfind(')')? + 2..];
    rest.split_whitespace().nth(2)?.parse().ok()
}

fn rss_of(pid: i32) -> u64 {
    fs::read_to_string(format!("/proc/{pid}/status"))
        .ok()
        .and_then(|s| {
            s.lines()
                .find(|l| l.starts_with("VmRSS:"))
                .and_then(|l| l.split_whitespace().nth(1)?.parse::<u64>().ok())
        })
        .map(|kb| kb * 1024)
        .unwrap_or(0)
}

fn read_u64(path: &Path) -> Option<u64> {
    fs::read_to_string(path).ok()?.trim().parse().ok()
}

/// Funktioniert `systemd-run --user --scope` hier? (dauert ~50 ms)
pub fn scope_available() -> bool {
    paths::which("systemd-run").is_some()
        && Command::new("systemd-run")
            .args(["--user", "--scope", "--quiet", "--collect", "--", "true"])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
}

/// Wartet, bis der gestartete Prozess in seiner neuen cgroup angekommen ist.
fn wait_for_cgroup(pid: u32, unit: &str) -> Option<PathBuf> {
    let deadline = Instant::now() + Duration::from_secs(5);
    while Instant::now() < deadline {
        if let Ok(text) = fs::read_to_string(format!("/proc/{pid}/cgroup")) {
            // cgroup v2: "0::/user.slice/.../tidyplay-xyz.scope"
            if let Some(path) = text.lines().find_map(|l| l.strip_prefix("0::"))
                && path.contains(unit)
            {
                return Some(Path::new("/sys/fs/cgroup").join(path.trim_start_matches('/')));
            }
        } else {
            return None; // Prozess schon weg
        }
        sleep(Duration::from_millis(20));
    }
    None
}

// ---------------------------------------------------------------------------
// Start
// ---------------------------------------------------------------------------

pub fn run(game: &Game, settings: &Settings, extra_args: &[String]) -> io::Result<Report> {
    let mut services = launchers::services_in(&game.prefix);
    services.extend(settings.cleanup_also.iter().cloned());
    let first_start = !game.prefix.join("drive_c").is_dir();
    let umu = paths::which("umu-run").ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::NotFound,
            "umu-run fehlt. Installieren mit: sudo pacman -S umu-launcher",
        )
    })?;

    fs::create_dir_all(&game.prefix)?;
    fs::create_dir_all(paths::logs())?;
    let log_path = game.log_path();
    if log_path.exists() {
        let _ = fs::rename(&log_path, log_path.with_extension("log.old"));
    }
    let log = fs::File::create(&log_path)?;

    // Programmkette: [gamemoderun] [mangohud] umu-run spiel.exe args…
    let mut chain: Vec<String> = Vec::new();
    if settings.use_gamemode() {
        chain.push("gamemoderun".into());
    }
    if settings.use_mangohud() {
        chain.push("mangohud".into());
    }
    chain.push(umu.to_string_lossy().into_owned());
    chain.push(game.exe.to_string_lossy().into_owned());
    chain.extend(settings.args.iter().cloned());
    chain.extend(extra_args.iter().cloned());

    let isolated = scope_available();
    let unit = format!("tidyplay-{}-{}", game.id, std::process::id());

    let mut cmd = if isolated {
        let mut c = Command::new("systemd-run");
        c.args(["--user", "--scope", "--quiet", "--collect"])
            .arg(format!("--unit={unit}"))
            .arg("--description")
            .arg(format!("tidyplay: {}", game.name));
        if let Some(limit) = &settings.memory_high {
            c.arg("-p").arg(format!("MemoryHigh={limit}"));
        }
        c.arg("--").args(&chain);
        c
    } else {
        use std::os::unix::process::CommandExt;
        let mut c = Command::new(&chain[0]);
        c.args(&chain[1..]).process_group(0);
        c
    };

    cmd.current_dir(game.workdir())
        .env("WINEPREFIX", &game.prefix)
        .env("GAMEID", settings.umu_id.as_deref().unwrap_or("umu-default"))
        .stdin(Stdio::null())
        .stdout(log.try_clone()?)
        .stderr(log);
    if let Some(store) = &settings.store {
        cmd.env("STORE", store);
    }
    if let Some(p) = proton::resolve(settings.proton.as_deref()) {
        cmd.env("PROTONPATH", p);
    }
    if settings.use_ntsync() {
        cmd.env("PROTON_USE_NTSYNC", "1");
    }
    cmd.envs(&settings.env);

    let started = Instant::now();
    let mut child = cmd.spawn()?;
    let mut splash = Helper::splash(&game.name, &game.id, first_start);
    let mut tray = Helper::tray(&game.name, &game.id, install::icon_of(game).as_deref(), &log_path);
    let mut tray_updated: Option<Instant> = None;

    // Ab jetzt Strg+C ignorieren: Das Spiel (gleiche Prozessgruppe) bekommt es
    // trotzdem und beendet sich – tidyplay bleibt am Leben, um aufzuräumen.
    // Wichtig: erst NACH dem Start setzen, sonst würde das Spiel es erben.
    unsafe {
        libc::signal(libc::SIGINT, libc::SIG_IGN);
        libc::signal(libc::SIGTERM, libc::SIG_IGN);
    }

    let tracker = isolated
        .then(|| wait_for_cgroup(child.id(), &unit))
        .flatten()
        .map(Tracker::Cgroup)
        .unwrap_or(Tracker::Fallback { pgid: child.id() as i32, prefix: game.prefix.clone() });
    let isolated = matches!(tracker, Tracker::Cgroup(_));

    // Phase 1: Warten, solange das Spiel läuft. Zwei Dinge können das Ende anzeigen:
    //   * Der Hauptprozess ist weg und es läuft kein echter Spielprozess mehr.
    //     (Launcher starten oft das Spiel und beenden sich selbst.)
    //   * Das Spiel lief und ist weg, aber ein Hilfsdienst hält Proton noch offen
    //     (z.B. Agent.exe von Battle.net). Dann nicht ewig auf Proton warten.
    let windows = if splash.is_open() { Windows::connect() } else { None };
    let mut peak = 0u64;
    let mut exit: Option<std::process::ExitStatus> = None;
    let mut game_seen: Option<Instant> = None;
    let mut idle_since: Option<Instant> = None;
    loop {
        if exit.is_none() {
            exit = child.try_wait()?;
        }
        let playing = foreground(&tracker.pids(), &services);
        if !playing.is_empty() {
            game_seen.get_or_insert_with(Instant::now);
            idle_since = None;
        } else if exit.is_some() {
            break;
        } else if game_seen.is_some()
            && idle_since.get_or_insert_with(Instant::now).elapsed() >= IDLE_LIMIT
        {
            break;
        }

        if splash.is_open() {
            let visible = windows.as_ref().is_some_and(|w| !w.of(&playing).is_empty());
            // Ohne X11 lässt sich das Fenster nicht erkennen – dann gilt eine Zeitgrenze.
            let limit = if windows.is_some() { 60 } else { 10 };
            if visible || game_seen.is_some_and(|t| t.elapsed() >= Duration::from_secs(limit)) {
                splash.close();
            } else if let Some(text) = explain::progress(&fs::read_to_string(&log_path).unwrap_or_default()) {
                splash.text(text);
            }
        }
        let memory = tracker.memory();
        if tray_updated.is_none_or(|t| t.elapsed() >= Duration::from_secs(5)) {
            tray_updated = Some(Instant::now());
            tray.text(&format!(
                "Läuft seit {} · RAM {}",
                paths::human_duration(started.elapsed()),
                paths::human_bytes(memory)
            ));
        }
        peak = peak.max(memory).max(tracker.kernel_peak());
        sleep(Duration::from_millis(500));
    }
    splash.close();
    tray.close();
    let duration = started.elapsed().saturating_sub(idle_since.map(|t| t.elapsed()).unwrap_or_default());
    peak = peak.max(tracker.kernel_peak());

    // Phase 2: Wine darf sich ein paar Sekunden selbst beenden (Spielstände!),
    // danach wird hart aufgeräumt.
    let grace = Instant::now() + Duration::from_secs(5);
    while Instant::now() < grace && !tracker.pids().is_empty() {
        sleep(Duration::from_millis(250));
    }
    let leftovers = tracker.pids();
    let cleaned = leftovers.len();
    if cleaned > 0 {
        let names: Vec<String> = leftovers.iter().map(|p| comm_of(*p)).collect();
        eprintln!("tidyplay: räume {cleaned} Reste auf: {}", names.join(", "));
        tracker.kill_all();
        let deadline = Instant::now() + Duration::from_secs(3);
        while Instant::now() < deadline && !tracker.pids().is_empty() {
            sleep(Duration::from_millis(100));
        }
        if !tracker.pids().is_empty() {
            notify::warn(
                "Nicht alles beendet",
                "Einige Prozesse ließen sich nicht beenden. `tidyplay status` zeigt Details.",
            );
        }
    }

    // Wurde Proton selbst aufgeräumt, gibt es keinen aussagekräftigen Exitcode.
    let exit_code = match exit {
        Some(status) => status.code(),
        None => {
            let _ = child.try_wait();
            None
        }
    };

    unsafe {
        libc::signal(libc::SIGINT, libc::SIG_DFL);
        libc::signal(libc::SIGTERM, libc::SIG_DFL);
    }

    Ok(Report { exit_code, peak_bytes: peak, cleaned, duration, isolated })
}

// ---------------------------------------------------------------------------
// Laufende Spiele finden (für `tidyplay status` und `tidyplay stop`)
// ---------------------------------------------------------------------------

pub struct Running {
    pub unit: String,
    pub dir: PathBuf,
    pub memory: u64,
    pub processes: usize,
}

pub fn running() -> Vec<Running> {
    let mut found = Vec::new();
    find_scopes(Path::new("/sys/fs/cgroup/user.slice"), 0, &mut found);
    found
        .into_iter()
        .map(|dir| {
            let mut pids = Vec::new();
            collect_cgroup_pids(&dir, &mut pids);
            Running {
                unit: dir.file_name().unwrap().to_string_lossy().trim_end_matches(".scope").to_string(),
                memory: read_u64(&dir.join("memory.current")).unwrap_or(0),
                processes: pids.len(),
                dir,
            }
        })
        .collect()
}

fn find_scopes(dir: &Path, depth: usize, out: &mut Vec<PathBuf>) {
    if depth > 6 {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else { return };
    for e in entries.flatten() {
        if !e.file_type().map(|t| t.is_dir()).unwrap_or(false) {
            continue;
        }
        let name = e.file_name().to_string_lossy().into_owned();
        if name.starts_with("tidyplay-") && name.ends_with(".scope") {
            out.push(e.path());
        } else {
            find_scopes(&e.path(), depth + 1, out);
        }
    }
}

impl Running {
    /// Gehört dieser Scope zu genau dieser Spiel-ID? ("tidyplay-<id>-<pid>")
    pub fn is(&self, id: &str) -> bool {
        unit_is(&self.unit, id)
    }
}

fn unit_is(unit: &str, id: &str) -> bool {
    unit.strip_prefix("tidyplay-")
        .and_then(|r| r.strip_prefix(id))
        .and_then(|r| r.strip_prefix('-'))
        .is_some_and(|pid| !pid.is_empty() && pid.bytes().all(|b| b.is_ascii_digit()))
}

pub fn kill_scope(dir: &Path) {
    Tracker::Cgroup(dir.to_path_buf()).kill_all();
}

/// Schließt alle Fenster des Spiels wie per Klick auf das X und räumt auf, sobald
/// keines mehr offen ist. Gibt false zurück, wenn ein Fenster offen bleibt –
/// etwa weil das Spiel nach dem Speichern fragt. Dann wird nichts abgewürgt.
pub fn close_scope(dir: &Path) -> bool {
    let tracker = Tracker::Cgroup(dir.to_path_buf());
    let Some(windows) = Windows::connect() else { return tracker.pids().is_empty() };
    let open = windows.of(&tracker.pids());
    // Kein Fenster zu finden heißt nicht, dass keines da ist (z.B. native
    // Wayland-Ausgabe). Dann nur aufräumen, wenn kein echtes Programm mehr läuft.
    if open.is_empty() && !foreground(&tracker.pids(), &[]).is_empty() {
        return false;
    }
    for w in open {
        windows.close(w);
    }
    let deadline = Instant::now() + Duration::from_secs(15);
    let mut gone_since: Option<Instant> = None;
    while Instant::now() < deadline {
        let pids = tracker.pids();
        if pids.is_empty() {
            return true;
        }
        if windows.of(&pids).is_empty() {
            // Kurz warten: Das Spiel könnte noch speichern oder nachfragen.
            if gone_since.get_or_insert_with(Instant::now).elapsed() >= Duration::from_secs(5) {
                tracker.kill_all();
                return true;
            }
        } else {
            gone_since = None;
        }
        sleep(Duration::from_millis(250));
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn background_detection() {
        assert!(is_background("wineserver", &[]));
        assert!(is_background("services.exe", &[]));
        assert!(is_background("winemenubuilder", &[])); // gekürzt auf 15 Zeichen
        assert!(is_background("UnityCrashHandl", &[]));
        assert!(!is_background("witcher3.exe", &[]));
        assert!(!is_background("EpicGamesLaunch", &[]));
        assert!(is_background("EpicGamesLaunch", &["EpicGamesLauncher.exe".into()]));
        assert!(is_background("umu.exe", &[]));
        assert!(is_background("lsass.exe", &[]));
    }

    #[test]
    fn unit_matches_exact_id() {
        assert!(unit_is("tidyplay-battlenet-28752", "battlenet"));
        assert!(!unit_is("tidyplay-battlenet-2-28752", "battlenet"));
        assert!(!unit_is("tidyplay-battlenet-28752", "battle"));
    }

    #[test]
    fn program_names() {
        assert_eq!(base_name("C:\\\\Spiele\\\\Foo.exe"), "Foo.exe");
        assert_eq!(base_name("/usr/bin/umu-run"), "umu-run");
    }
}
