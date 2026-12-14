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
use crate::lang::{pick, t};
use crate::ui::Helper;
use crate::windows::Windows;
use crate::{explain, install, launchers, notify, paths, proton, setup};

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

/// Ist das eindeutig das gestartete Programm? Beim Start laufen kurz Linux-Helfer und
/// Windows-Bordmittel mit. Würden die als Spiel gelten, könnte ein langsamer Start
/// (erster Start, volle Festplatte, wenig RAM) als "Spiel ist schon zu Ende" zählen.
fn is_game_program(command: &str) -> bool {
    let command = command.replace('\\', "/").to_lowercase();
    command.ends_with(".exe") && !command.contains(":/windows/") && !command.contains("/drive_c/windows/")
}

fn is_game(pid: i32) -> bool {
    let cmdline = fs::read(format!("/proc/{pid}/cmdline")).unwrap_or_default();
    is_game_program(&String::from_utf8_lossy(cmdline.split(|b| *b == 0).next().unwrap_or_default()))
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
            Tracker::Fallback { .. } => self.pids().iter().map(|p| status_bytes(*p, "VmRSS:")).sum(),
        }
    }

    /// Zusätzlich in den Swap ausgelagert.
    fn swapped(&self) -> u64 {
        match self {
            Tracker::Cgroup(dir) => read_u64(&dir.join("memory.swap.current")).unwrap_or(0),
            Tracker::Fallback { .. } => self.pids().iter().map(|p| status_bytes(*p, "VmSwap:")).sum(),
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

/// Ein Wert aus /proc/<pid>/status, z.B. "VmRSS:".
fn status_bytes(pid: i32, key: &str) -> u64 {
    fs::read_to_string(format!("/proc/{pid}/status"))
        .ok()
        .and_then(|s| {
            s.lines()
                .find(|l| l.starts_with(key))
                .and_then(|l| l.split_whitespace().nth(1)?.parse::<u64>().ok())
        })
        .map(|kb| kb * 1024)
        .unwrap_or(0)
}

fn read_u64(path: &Path) -> Option<u64> {
    fs::read_to_string(path).ok()?.trim().parse().ok()
}

// ---------------------------------------------------------------------------
// Spiele, die aus einem Launcher heraus laufen
// ---------------------------------------------------------------------------

/// Ein Spiel neben einem laufenden Launcher, z.B. WoW neben Battle.net.
struct LauncherGame {
    /// Dateiname, z.B. "Wow.exe"
    program: String,
    /// Pfad der .exe im Prefix, falls auffindbar
    exe: Option<PathBuf>,
    /// Speicher samt ausgelagertem Teil
    memory: u64,
    launcher: &'static str,
    launcher_memory: u64,
    /// Davon ausgelagert, Spiel und Launcher zusammen
    swapped: u64,
}

impl LauncherGame {
    fn display_name(&self) -> String {
        self.exe
            .as_deref()
            .and_then(crate::pe::product_name)
            .unwrap_or_else(|| Path::new(&self.program).file_stem().unwrap_or_default().to_string_lossy().into_owned())
    }

    fn memory_text(&self, name: &str) -> String {
        format!(
            "{name} {} · {} {}{}",
            paths::human_bytes(self.memory),
            self.launcher,
            paths::human_bytes(self.launcher_memory),
            swap_note(self.swapped).unwrap_or_default()
        )
    }
}

/// Hinweis, wenn spürbar viel ausgelagert ist – dann kann es ruckeln.
pub fn swap_note(swapped: u64) -> Option<String> {
    (swapped >= 100 * 1024 * 1024)
        .then(|| t!(" · davon {} ausgelagert", " · {} of it swapped out", paths::human_bytes(swapped)))
}

/// Das in der Kontrollleiste gezeigte Spiel.
struct CurrentGame {
    program: String,
    name: String,
    icon: Option<PathBuf>,
    since: Instant,
}

/// Kleinere Programme neben dem Launcher (Updater, Absturzmelder) sind kein Spiel.
const GAME_MIN_MEMORY: u64 = 100 * 1024 * 1024;

/// Belegter Speicher eines Prozesses: (im RAM, zusätzlich ausgelagert).
/// Absichtlich nicht smaps – das kann ein laufendes Spiel kurz ausbremsen.
fn memory_of(pid: i32) -> (u64, u64) {
    let status = fs::read_to_string(format!("/proc/{pid}/status")).unwrap_or_default();
    let kb = |key: &str| -> u64 {
        status
            .lines()
            .find_map(|l| l.strip_prefix(key))
            .and_then(|v| v.split_whitespace().next()?.parse().ok())
            .unwrap_or(0)
    };
    ((kb("RssAnon:") + kb("RssShmem:")) * 1024, kb("VmSwap:") * 1024)
}

/// Sucht unter den Vordergrundprozessen das größte Programm, das nicht der Launcher ist.
fn game_in_launcher(foreground: &[i32], prefix: &Path) -> Option<LauncherGame> {
    let mut launcher = None;
    let mut launcher_memory = 0;
    let mut launcher_swapped = 0;
    // Programm -> (RAM + Swap, davon Swap, ein Prozess davon)
    let mut games: std::collections::BTreeMap<String, (u64, u64, i32)> = Default::default();
    for pid in foreground {
        let program = program_of(*pid);
        let (ram, swap) = memory_of(*pid);
        if let Some(name) = launchers::name_of_client(&program) {
            launcher = Some(name);
            launcher_memory += ram + swap;
            launcher_swapped += swap;
        } else if program.to_lowercase().ends_with(".exe") {
            let entry = games.entry(program).or_insert((0, 0, *pid));
            entry.0 += ram + swap;
            entry.1 += swap;
        }
    }
    let launcher = launcher?;
    let (program, (memory, swapped, pid)) =
        games.into_iter().filter(|(_, g)| g.0 >= GAME_MIN_MEMORY).max_by_key(|(_, g)| g.0)?;
    Some(LauncherGame { exe: exe_in_prefix(pid, prefix), program, memory, launcher, launcher_memory, swapped: swapped + launcher_swapped })
}

/// "C:\\Spiele\\Foo.exe" aus der Befehlszeile -> Datei im Prefix.
fn exe_in_prefix(pid: i32, prefix: &Path) -> Option<PathBuf> {
    let cmdline = fs::read(format!("/proc/{pid}/cmdline")).ok()?;
    let program = String::from_utf8_lossy(cmdline.split(|b| *b == 0).next()?).replace('\\', "/");
    let rel = program.strip_prefix("C:/").or_else(|| program.strip_prefix("c:/"))?;
    if rel.split('/').any(|part| part == "..") {
        return None;
    }
    Some(prefix.join("drive_c").join(rel)).filter(|p| p.is_file())
}

fn running_for(since: Instant) -> String {
    t!("Läuft seit {}", "Running for {}", paths::human_duration(since.elapsed()))
}

/// Zustand für das Symbol: Titel, Laufzeit, RAM, Spielname, Icon – durch Tabs getrennt.
fn tray_line(game: &Game, started: Instant, (memory, swapped): (u64, u64), playing: Option<(&LauncherGame, &CurrentGame)>) -> String {
    let fields = match playing {
        Some((p, c)) => [
            t!("{} (über {})", "{} (via {})", c.name, p.launcher),
            running_for(c.since),
            p.memory_text(&c.name),
            c.name.clone(),
            c.icon.as_ref().map(|i| i.to_string_lossy().into_owned()).unwrap_or_default(),
        ],
        None => [
            game.name.clone(),
            running_for(started),
            t!("RAM {}{}", "Memory {}{}", paths::human_bytes(memory + swapped), swap_note(swapped).unwrap_or_default()),
            String::new(),
            String::new(),
        ],
    };
    fields.map(|f| f.replace(['\t', '\n', '\r'], " ")).join("\t")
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
    let umu = paths::umu_run().ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::NotFound,
            t!("umu-run fehlt. So installierst du es: {}", "umu-run is missing. How to install it: {}", setup::umu_hint()),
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
    let mut current: Option<CurrentGame> = None;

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
        if game_seen.is_none() && playing.iter().any(|p| is_game(*p)) {
            game_seen = Some(Instant::now());
        }
        if !playing.is_empty() {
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
            let playing = game_in_launcher(&playing, &game.prefix);
            // Name und Icon nur beim Wechsel ermitteln, dafür wird die .exe gelesen.
            if playing.as_ref().map(|p| &p.program) != current.as_ref().map(|c| &c.program) {
                current = playing.as_ref().map(|p| CurrentGame {
                    program: p.program.clone(),
                    name: p.display_name(),
                    icon: p.exe.as_deref().and_then(|exe| install::running_icon(&game.id, exe)),
                    since: Instant::now(),
                });
            }
            tray.text(&tray_line(game, started, (memory, tracker.swapped()), playing.as_ref().zip(current.as_ref())));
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
        eprintln!("tidyplay: {}", t!("räume {cleaned} Reste auf: {}", "cleaning up {cleaned} leftovers: {}", names.join(", ")));
        tracker.kill_all();
        let deadline = Instant::now() + Duration::from_secs(3);
        while Instant::now() < deadline && !tracker.pids().is_empty() {
            sleep(Duration::from_millis(100));
        }
        if !tracker.pids().is_empty() {
            notify::warn(
                pick("Nicht alles beendet", "Not everything was closed"),
                pick(
                    "Einige Prozesse ließen sich nicht beenden. `tidyplay status` zeigt Details.",
                    "Some processes could not be stopped. `tidyplay status` shows details.",
                ),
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
    pub swapped: u64,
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
                swapped: read_u64(&dir.join("memory.swap.current")).unwrap_or(0),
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
    /// Spiel-ID aus dem Namen des Scopes ("tidyplay-<id>-<pid>").
    pub fn id(&self) -> &str {
        let rest = self.unit.strip_prefix("tidyplay-").unwrap_or(&self.unit);
        rest.rsplit_once('-').map(|(id, _)| id).unwrap_or(rest)
    }

    /// Läuft gerade ein Spiel aus einem Launcher, dann dessen RAM-Aufteilung.
    pub fn breakdown(&self) -> Option<String> {
        let prefix = paths::prefixes().join(self.id());
        let mut pids = Vec::new();
        collect_cgroup_pids(&self.dir, &mut pids);
        let game = game_in_launcher(&foreground(&pids, &launchers::services_in(&prefix)), &prefix)?;
        Some(game.memory_text(&game.display_name()))
    }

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

/// Schließt nur das Spiel, der Launcher bleibt offen. None = gerade läuft keines.
pub fn close_game(dir: &Path, prefix: &Path) -> Option<(String, bool)> {
    let scope = Tracker::Cgroup(dir.to_path_buf());
    let services = launchers::services_in(prefix);
    let game = game_in_launcher(&foreground(&scope.pids(), &services), prefix)?;
    let name = game.display_name();
    let pids = || -> Vec<i32> {
        scope.pids().into_iter().filter(|p| program_of(*p).eq_ignore_ascii_case(&game.program)).collect()
    };
    let Some(windows) = Windows::connect() else { return Some((name, false)) };
    if windows.of(&pids()).is_empty() {
        return Some((name, false));
    }
    let closed = close_windows(&windows, &pids, &|| {
        for pid in pids() {
            unsafe { libc::kill(pid, libc::SIGKILL) };
        }
    });
    Some((name, closed))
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
    close_windows(&windows, &|| tracker.pids(), &|| tracker.kill_all())
}

/// Fenster schließen und warten, bis die Prozesse weg sind. Ist nur noch das Fenster
/// weg (Programm steckt im Tray), räumt `kill` den Rest ab.
fn close_windows(windows: &Windows, pids: &dyn Fn() -> Vec<i32>, kill: &dyn Fn()) -> bool {
    for w in windows.of(&pids()) {
        windows.close(w);
    }
    let deadline = Instant::now() + Duration::from_secs(15);
    let mut gone_since: Option<Instant> = None;
    while Instant::now() < deadline {
        let alive = pids();
        if alive.is_empty() {
            return true;
        }
        if windows.of(&alive).is_empty() {
            // Kurz warten: Das Spiel könnte noch speichern oder nachfragen.
            if gone_since.get_or_insert_with(Instant::now).elapsed() >= Duration::from_secs(5) {
                kill();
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
    fn only_the_program_itself_counts_as_game() {
        assert!(is_game_program(r"C:\Program Files (x86)\World of Warcraft\_forever_\Wow.exe"));
        assert!(is_game_program("/home/user/Downloads/Setup.EXE"));
        assert!(!is_game_program("/usr/bin/systemd-run"));
        assert!(!is_game_program("true"));
        assert!(!is_game_program(r"C:\windows\system32\regsvr32.exe"));
        assert!(!is_game_program("/x/prefixes/a/drive_c/windows/system32/msiexec.exe"));
    }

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
