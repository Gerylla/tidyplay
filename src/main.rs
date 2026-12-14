//! tidyplay – startet Windows-Spiele unter Linux schlank und räumt danach garantiert auf.

mod config;
mod explain;
mod game;
mod install;
mod lang;
mod launchers;
mod notify;
mod paths;
mod pe;
mod proton;
mod runner;
mod setup;
mod ui;
mod windows;

use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Duration;

use game::Game;
use lang::{pick, t};

const HELP_DE: &str = "\
tidyplay – Windows-Programme und -Spiele unter Linux, schlank und ohne Reste

Einfach so:
  tidyplay setup              einmal ausführen – danach startet ein Doppelklick
                              auf eine .exe das Spiel bzw. den Installer
  tidyplay <datei.exe>        Spiel oder Installer starten

Befehle:
  run <datei.exe> [-- args]   Spiel starten (Argumente nach -- gehen ans Spiel)
      --in <spiel-id>         im Ordner eines vorhandenen Spiels (Patch, DLC)
  status                      laufende Spiele mit RAM-Verbrauch
  open <datei.exe>            wie ein Doppelklick: fragt bei neuen Dateien nach
  stop [spiel-id] [--force]   Spiele sauber schließen; --force beendet sofort
  stop <spiel-id> --game      nur das Spiel schließen, der Launcher bleibt offen
  list                        alle Spiele/Prefixe mit Größe
  add <datei.exe> [name]      Startmenü-Eintrag von Hand anlegen
  config <datei.exe|id>       Einstellungen für ein Spiel öffnen
  remove <id>                 Spiel-Prefix samt Einträgen löschen (Frage im Terminal)
  uninstall <id>              dasselbe mit Fenster, wie per Rechtsklick im Startmenü
  doctor                      Systemcheck
  setup                       Einrichtung (Doppelklick, ~/.local/bin)

Nach einem Installer erkennt tidyplay das neue Spiel selbst und legt es ins Startmenü.
";

const HELP_EN: &str = "\
tidyplay – Windows games and programs on Linux, lean and without leftovers

Just use it:
  tidyplay setup              run once – after that, double-clicking an .exe
                              starts the game or the installer
  tidyplay <file.exe>         start a game or installer

Commands:
  run <file.exe> [-- args]    start a game (arguments after -- go to the game)
      --in <game-id>          in the folder of an existing game (patch, DLC)
  status                      running games and their memory use
  open <file.exe>             like a double-click: asks first for new files
  stop [game-id] [--force]    close games properly; --force quits immediately
  stop <game-id> --game       close only the game, the launcher stays open
  list                        all games/prefixes with their size
  add <file.exe> [name]       create a start menu entry by hand
  config <file.exe|id>        open the settings for a game
  remove <id>                 delete a game prefix and its entries (asks in the terminal)
  uninstall <id>              the same with a window, like right-clicking in the start menu
  doctor                      system check
  setup                       set up (double-click, ~/.local/bin)

After an installer has run, tidyplay finds the new game and adds it to the start menu.
";

fn help() -> &'static str {
    pick(HELP_DE, HELP_EN)
}

fn main() -> ExitCode {
    let mut args = std::env::args().skip(1);
    let Some(first) = args.next() else {
        print!("{}", help());
        print_status();
        return ExitCode::SUCCESS;
    };
    let rest: Vec<String> = args.collect();

    let result: Result<i32, String> = match first.as_str() {
        "run" => match rest.split_first() {
            Some((flag, more)) if flag == "--in" => match more {
                [id, exe, extra @ ..] => cmd_run_in(Path::new(exe), id, strip_dashes(extra)),
                _ => Err(t!("Beispiel: tidyplay run --in <spiel-id> ~/Downloads/patch.exe", "Example: tidyplay run --in <game-id> ~/Downloads/patch.exe")),
            },
            Some((exe, extra)) => cmd_run(Path::new(exe), strip_dashes(extra)),
            None => Err(t!("Welche .exe? Beispiel: tidyplay run ~/Downloads/setup.exe", "Which .exe? Example: tidyplay run ~/Downloads/setup.exe")),
        },
        "open" => match rest.first() {
            Some(exe) => cmd_open(Path::new(exe)),
            None => Err(t!("Welche .exe? Beispiel: tidyplay open ~/Downloads/setup.exe", "Which .exe? Example: tidyplay open ~/Downloads/setup.exe")),
        },
        "status" => {
            print_status();
            Ok(0)
        }
        "stop" => {
            let has = |flag: &str| rest.iter().any(|a| a == flag);
            let id = rest.iter().find(|a| !a.starts_with("--")).map(String::as_str);
            match (id, has("--game")) {
                (Some(id), true) => cmd_stop_game(id),
                (None, true) => Err(t!("Welcher Launcher? Beispiel: tidyplay stop battlenet --game", "Which launcher? Example: tidyplay stop battlenet --game")),
                (id, false) => cmd_stop(id, has("--force")),
            }
        }
        "list" | "ls" => cmd_list(),
        "add" => match rest.first() {
            Some(exe) => cmd_add(Path::new(exe), rest.get(1).map(String::as_str)),
            None => Err(t!("Welche .exe? Beispiel: tidyplay add ~/Games/Foo/foo.exe", "Which .exe? Example: tidyplay add ~/Games/Foo/foo.exe")),
        },
        "config" => match rest.first() {
            Some(target) => cmd_config(target),
            None => Err(t!("Für welches Spiel? `tidyplay list` zeigt die IDs.", "For which game? `tidyplay list` shows the IDs.")),
        },
        "remove" | "rm" => match rest.first() {
            Some(id) => cmd_remove(id),
            None => Err(t!("Welches Spiel? `tidyplay list` zeigt die IDs.", "Which game? `tidyplay list` shows the IDs.")),
        },
        "uninstall" => match rest.first() {
            Some(id) => cmd_uninstall(id),
            None => Err(t!("Welches Spiel? `tidyplay list` zeigt die IDs.", "Which game? `tidyplay list` shows the IDs.")),
        },
        "setup" => setup::setup().map(|_| 0).map_err(|e| e.to_string()),
        "doctor" => Ok(if setup::doctor() { 0 } else { 1 }),
        "help" | "-h" | "--help" => {
            print!("{}", help());
            Ok(0)
        }
        "--version" | "-V" => {
            println!("tidyplay {}", env!("CARGO_PKG_VERSION"));
            Ok(0)
        }
        // `tidyplay spiel.exe` – auch für Dateimanager und binfmt
        other if Path::new(other).is_file() => cmd_run(Path::new(other), strip_dashes(&rest)),
        other => Err(t!("Unbekannter Befehl oder Datei nicht gefunden: {other}\n\n{}", "Unknown command or file not found: {other}\n\n{}", help())),
    };

    match result {
        Ok(code) => ExitCode::from(code.clamp(0, 255) as u8),
        Err(msg) => {
            // Aus dem Dateimanager gestartet gibt es kein Terminal, das jemand liest.
            if matches!(first.as_str(), "run" | "open" | "uninstall") && !io::IsTerminal::is_terminal(&io::stderr()) {
                ui::error(pick("Das hat nicht geklappt", "That did not work"), &msg, None);
            }
            notify::error("tidyplay", &msg);
            ExitCode::FAILURE
        }
    }
}

fn strip_dashes(args: &[String]) -> &[String] {
    match args.first() {
        Some(a) if a == "--" => &args[1..],
        _ => args,
    }
}

// ---------------------------------------------------------------------------

fn cmd_run(exe: &Path, extra: &[String]) -> Result<i32, String> {
    run_game(Game::resolve(exe).map_err(|e| e.to_string())?, extra)
}

fn cmd_run_in(exe: &Path, id: &str, extra: &[String]) -> Result<i32, String> {
    run_game(Game::resolve_in(exe, id).map_err(|e| e.to_string())?, extra)
}

/// Doppelklick: Bekannte Spiele starten direkt, bei neuen Dateien wird einmal gefragt.
fn cmd_open(exe: &Path) -> Result<i32, String> {
    let game = Game::resolve(exe).map_err(|e| e.to_string())?;
    let installer = install::looks_like_installer(&game.exe);
    let in_prefix = game.exe.starts_with(paths::prefixes());
    if in_prefix || (!installer && game.prefix.is_dir()) {
        return run_game(game, &[]);
    }
    check_exe(&game.exe)?;
    let games: Vec<(String, String)> = prefix_ids()
        .into_iter()
        .filter_map(|id| {
            let names: Vec<String> = install::entries_of(&id).iter().map(|e| desktop_name(e)).collect();
            (!names.is_empty()).then(|| (id, names.join(", ")))
        })
        .collect();
    match ui::ask(&game.exe, &game.name, installer, &games) {
        Some(ui::Choice::Existing(id)) => cmd_run_in(exe, &id, &[]),
        Some(ui::Choice::Cancel) => Ok(0),
        Some(ui::Choice::Own) | None => run_game(game, &[]),
    }
}

/// Jede Windows-Programmdatei beginnt mit "MZ". Abgebrochene Downloads oder als .exe
/// gespeicherte Webseiten fallen hier auf, bevor ein Prefix angelegt wird.
fn check_exe(exe: &Path) -> Result<(), String> {
    use std::io::Read;
    if exe.extension().is_none_or(|e| !e.eq_ignore_ascii_case("exe")) {
        return Ok(());
    }
    let mut magic = [0u8; 2];
    let read = std::fs::File::open(exe).and_then(|mut f| f.read_exact(&mut magic));
    if read.is_ok() && &magic == b"MZ" {
        return Ok(());
    }
    Err(t!(
        "„{}“ ist kein gültiges Windows-Programm. Vielleicht wurde der Download abgebrochen – lade die Datei am besten noch einmal herunter.",
        "“{}” is not a valid Windows program. The download may have been interrupted – try downloading the file again.",
        exe.file_name().unwrap_or_default().to_string_lossy()
    ))
}

fn run_game(game: Game, extra: &[String]) -> Result<i32, String> {
    check_exe(&game.exe)?;
    let settings = config::load(&game.id);
    let installer = install::looks_like_installer(&game.exe);

    if !setup::handles_exe_files() && std::io::IsTerminal::is_terminal(&io::stderr()) {
        eprintln!(
            "{}",
            pick(
                "tidyplay: Tipp – einmal `tidyplay setup` ausführen, dann reicht ein Doppelklick auf .exe-Dateien.",
                "tidyplay: Tip – run `tidyplay setup` once, then you can simply double-click .exe files.",
            )
        );
    }
    notify::info(
        if installer {
            pick("Installer startet", "Starting installer")
        } else {
            pick("Programm startet", "Starting program")
        },
        &t!("„{}“", "“{}”", game.name),
    );

    let before = install::snapshot(&game.prefix);
    let report = runner::run(&game, &settings, extra).map_err(|e| e.to_string())?;
    install::register_new(&game, &before);

    // Portables Spiel außerhalb eines Prefix, das eine Weile lief -> automatisch ins Startmenü.
    let in_prefix = game.exe.starts_with(paths::prefixes());
    if !in_prefix && !installer && report.duration >= Duration::from_secs(60) && install::entries_of(&game.id).is_empty() {
        let name = entry_name(&game);
        if install::create_entry(&game.id, &name, &game.exe).is_ok() {
            notify::info(pick("Zum Startmenü hinzugefügt", "Added to the start menu"), &t!("„{name}“", "“{name}”"));
        }
    }

    let code = report.exit_code.unwrap_or(0);
    let mut summary = t!(
        "Laufzeit {} · RAM-Spitze {}",
        "Ran for {} · peak memory {}",
        paths::human_duration(report.duration),
        paths::human_bytes(report.peak_bytes)
    );
    if report.cleaned > 0 {
        summary.push_str(&t!(" · {} Reste aufgeräumt", " · {} leftovers cleaned up", report.cleaned));
    }
    if !report.isolated {
        summary.push_str(pick(" · ohne systemd-Isolation", " · without systemd isolation"));
    }

    if code != 0 && report.duration < Duration::from_secs(20) {
        let title = t!("„{}“ konnte nicht gestartet werden", "“{}” could not be started", game.name);
        let log = std::fs::read(game.log_path()).unwrap_or_default();
        let text = explain::failure(&String::from_utf8_lossy(&log), &game.exe);
        ui::error(&title, &text, Some(&game.log_path()));
        let details = t!("Fehlercode {code}, Protokoll: {}", "Error code {code}, log: {}", game.log_path().display());
        notify::error(&title, &format!("{text}\n{details}"));
    } else if settings.notify_on_exit() {
        notify::info(&t!("„{}“ beendet", "“{}” closed", game.name), &summary);
    } else {
        eprintln!("tidyplay: {summary}");
    }
    Ok(code)
}

/// Schöner Name für einen Startmenü-Eintrag: Spielordner, außer der ist generisch.
fn entry_name(game: &Game) -> String {
    const GENERIC: &[&str] = &["bin", "bin64", "x64", "x86", "win64", "win32", "binaries", "game", "release", "shipping"];
    let mut dir = game.exe.parent();
    while let Some(d) = dir {
        let name = d.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        if name.is_empty() || game::is_loose_location(d) {
            break;
        }
        if !GENERIC.contains(&name.to_lowercase().as_str()) {
            return name;
        }
        dir = d.parent();
    }
    game.name.clone()
}

fn print_status() {
    let running = runner::running();
    if running.is_empty() {
        println!("{}", pick("Gerade läuft nichts über tidyplay.", "Nothing is running through tidyplay right now."));
        return;
    }
    println!("{}", pick("Laufende Programme:", "Running programs:"));
    for r in running {
        let processes = t!("{} Prozesse", "{} processes", r.processes);
        println!("  {:<50} {:>10}  {processes}", r.unit, paths::human_bytes(r.memory + r.swapped));
        let breakdown = r.breakdown().or_else(|| runner::swap_note(r.swapped).map(|s| s.trim_start_matches(" · ").to_string()));
        if let Some(text) = breakdown {
            println!("      {text}");
        }
    }
}

fn cmd_stop_game(id: &str) -> Result<i32, String> {
    let Some(r) = runner::running().into_iter().find(|r| r.is(id)) else {
        println!("{}", pick("Nichts zu beenden.", "Nothing to close."));
        return Ok(0);
    };
    match runner::close_game(&r.dir, &paths::prefixes().join(id)) {
        Some((name, true)) => println!("  ✔ {}", t!("beendet: {name}", "closed: {name}")),
        Some((name, false)) => {
            println!("{}", still_open(&name));
            return Ok(1);
        }
        None => println!("{}", pick("Gerade läuft kein Spiel aus dem Launcher.", "No game from this launcher is running right now.")),
    }
    Ok(0)
}

fn still_open(name: &str) -> String {
    t!(
        "  · noch offen: {name} – vielleicht fragt das Programm nach dem Speichern.",
        "  · still open: {name} – the program may be asking whether to save."
    )
}

fn cmd_stop(id: Option<&str>, force: bool) -> Result<i32, String> {
    let targets: Vec<_> = runner::running()
        .into_iter()
        .filter(|r| id.is_none_or(|id| r.is(id)))
        .collect();
    if targets.is_empty() {
        println!("{}", pick("Nichts zu beenden.", "Nothing to close."));
        return Ok(0);
    }
    let mut open = 0;
    for r in &targets {
        if force {
            runner::kill_scope(&r.dir);
        } else if !runner::close_scope(&r.dir) {
            open += 1;
            println!("{}", still_open(&r.unit));
            continue;
        }
        println!("  ✔ {}", t!("beendet: {}", "closed: {}", r.unit));
    }
    if open > 0 {
        println!("\n{}: tidyplay stop --force", pick("Sofort beenden, ohne zu speichern", "Quit immediately without saving"));
    }
    Ok(if open > 0 { 1 } else { 0 })
}

fn desktop_name(entry: &Path) -> String {
    std::fs::read_to_string(entry)
        .ok()
        .and_then(|t| t.lines().find_map(|l| l.strip_prefix("Name=").map(str::to_string)))
        .unwrap_or_default()
}

fn prefix_ids() -> Vec<String> {
    let mut ids: Vec<String> = std::fs::read_dir(paths::prefixes())
        .map(|it| it.flatten().filter(|e| e.path().is_dir()).map(|e| e.file_name().to_string_lossy().into_owned()).collect())
        .unwrap_or_default();
    ids.sort();
    ids
}

fn cmd_list() -> Result<i32, String> {
    let ids = prefix_ids();
    if ids.is_empty() {
        println!(
            "{}",
            pick(
                "Noch keine Spiele. Starte eine .exe mit `tidyplay <datei.exe>` oder per Doppelklick.",
                "No games yet. Start an .exe with `tidyplay <file.exe>` or by double-clicking it.",
            )
        );
        return Ok(0);
    }
    println!("{:<45} {:>10}  {}", "ID", pick("Größe", "Size"), pick("Startmenü", "Start menu"));
    let mut total = 0;
    for id in ids {
        let size = paths::dir_size(&paths::prefixes().join(&id));
        total += size;
        let names: Vec<String> = install::entries_of(&id).iter().map(|e| desktop_name(e)).collect();
        let names = if names.is_empty() { "–".to_string() } else { names.join(", ") };
        println!("{:<45} {:>10}  {}", id, paths::human_bytes(size), names);
    }
    println!("\n{}: {}", pick("Gesamt", "Total"), paths::human_bytes(total));
    Ok(0)
}

fn cmd_add(exe: &Path, name: Option<&str>) -> Result<i32, String> {
    let game = Game::resolve(exe).map_err(|e| e.to_string())?;
    let name = name.map(str::to_string).unwrap_or_else(|| entry_name(&game));
    let path = install::create_entry(&game.id, &name, &game.exe).map_err(|e| e.to_string())?;
    println!("✔ {} ({})", t!("„{name}“ ist im Startmenü", "“{name}” is in the start menu"), path.display());
    Ok(0)
}

/// Spiel-ID aus einer .exe oder direkt als ID.
fn resolve_id(target: &str) -> Result<String, String> {
    if Path::new(target).is_file() {
        return Game::resolve(Path::new(target)).map(|g| g.id).map_err(|e| e.to_string());
    }
    if paths::is_safe_id(target) && paths::prefixes().join(target).is_dir() {
        return Ok(target.to_string());
    }
    Err(game::not_found(target))
}

fn cmd_config(target: &str) -> Result<i32, String> {
    let id = resolve_id(target)?;
    let path = config::game_config_path(&id);
    if !path.exists() {
        std::fs::create_dir_all(paths::game_configs()).map_err(|e| e.to_string())?;
        std::fs::write(&path, config::template()).map_err(|e| e.to_string())?;
    }
    println!("{}", path.display());
    if paths::which("xdg-open").is_some() {
        let _ = std::process::Command::new("xdg-open").arg(&path).spawn();
    }
    Ok(0)
}

fn cmd_remove(target: &str) -> Result<i32, String> {
    let id = resolve_id(target)?;
    let prefix = paths::prefixes().join(&id);
    let entries = install::entries_of(&id);
    println!(
        "{}",
        t!(
            "Lösche „{id}“ ({}): Prefix inkl. installierter Spiele und Spielstände darin, {} Startmenü-Eintrag/Einträge.",
            "Deleting “{id}” ({}): the prefix including installed games and saves in it, and {} start menu entry/entries.",
            paths::human_bytes(paths::dir_size(&prefix)),
            entries.len()
        )
    );
    print!("{} ", pick("Wirklich löschen? [j/N]", "Really delete? [y/N]"));
    io::stdout().flush().ok();
    let mut answer = String::new();
    io::stdin().read_line(&mut answer).ok();
    if !matches!(answer.trim().to_lowercase().as_str(), "j" | "ja" | "y" | "yes") {
        println!("{}", pick("Abgebrochen.", "Cancelled."));
        return Ok(0);
    }

    ensure_stopped(&id)?;
    delete_game(&id, false)?;
    println!("✔ {}", pick("gelöscht", "deleted"));
    Ok(0)
}

/// Ein laufendes Spiel zu löschen würde Spielstände zerreißen.
fn ensure_stopped(id: &str) -> Result<(), String> {
    if runner::running().iter().any(|r| r.is(id)) {
        return Err(t!(
            "Das Programm läuft gerade. Beende es zuerst und versuche es dann noch einmal.",
            "The program is running right now. Close it first, then try again."
        ));
    }
    Ok(())
}

/// Rechtsklick im Startmenü: nachfragen, dann löschen.
fn cmd_uninstall(target: &str) -> Result<i32, String> {
    let id = resolve_id(target)?;
    ensure_stopped(&id)?;
    let prefix = paths::prefixes().join(&id);
    let names: Vec<String> = install::entries_of(&id).iter().map(|e| desktop_name(e)).collect();
    let name = names.first().cloned().unwrap_or_else(|| id.clone());

    let mut text = t!("Belegt {}.", "Uses {}.", paths::human_bytes(paths::dir_size(&prefix)));
    if names.len() > 1 {
        text.push_str(&t!(
            " Diese Programme gehören zusammen und werden alle entfernt: {}.",
            " These programs belong together and will all be removed: {}.",
            names.join(", ")
        ));
    }
    if launchers::has_launcher(&prefix) {
        text.push_str(pick(
            " Auch alle Spiele, die du darüber installiert hast, werden gelöscht.",
            " All games you installed through it will be deleted too.",
        ));
    }
    let title = if names.len() > 1 { names.join(", ") } else { name };

    let Some(answer) = ui::confirm_uninstall(&title, &text) else {
        return Err(t!(
            "Dafür fehlt die Oberfläche tidyplay-ui. Im Terminal geht es mit: tidyplay remove {id}",
            "This needs tidyplay-ui, which is not installed. In the terminal you can use: tidyplay remove {id}"
        ));
    };
    let Some(keep) = answer else { return Ok(0) };
    ensure_stopped(&id)?; // könnte inzwischen gestartet worden sein
    let saves = delete_game(&id, keep)?;
    let text = match saves {
        Some(dir) => t!("Die Spielstände und Einstellungen liegen in {}", "Your saves and settings are in {}", dir.display()),
        None => t!("Alle zugehörigen Dateien wurden gelöscht.", "All of its files were deleted."),
    };
    let title = t!("„{title}“ wurde deinstalliert", "“{title}” was uninstalled");
    ui::error(&title, &text, None);
    notify::info(&title, &text);
    Ok(0)
}

/// Löscht ein Spiel samt Einträgen. Mit `keep_saves` wandert der Windows-Benutzerordner
/// (Dokumente, gespeicherte Spiele, AppData) vorher nach `saves/` – der Pfad kommt zurück.
fn delete_game(id: &str, keep_saves: bool) -> Result<Option<PathBuf>, String> {
    if !paths::is_safe_id(id) {
        return Err(t!("Ungültige Spiel-ID: {id}", "Invalid game ID: {id}"));
    }
    let prefix = paths::prefixes().join(id);
    let users = prefix.join("drive_c/users");
    let mut saved = None;
    if keep_saves && users.is_dir() {
        std::fs::create_dir_all(paths::saves()).map_err(|e| e.to_string())?;
        let target = (1..)
            .map(|n| paths::saves().join(if n == 1 { id.to_string() } else { format!("{id}-{n}") }))
            .find(|p| !p.exists())
            .unwrap_or_default();
        // Klappt das nicht, wird auch nichts gelöscht.
        std::fs::rename(&users, &target)
            .map_err(|e| t!("Spielstände konnten nicht gesichert werden, es wurde nichts gelöscht: {e}", "The saves could not be backed up, so nothing was deleted: {e}"))?;
        saved = Some(target);
    }
    // Erst der Prefix: Scheitert das, bleibt der Startmenü-Eintrag für einen neuen Versuch.
    std::fs::remove_dir_all(&prefix)
        .map_err(|e| t!("Der Spielordner konnte nicht vollständig gelöscht werden: {e}", "The game folder could not be deleted completely: {e}"))?;

    let mut to_delete = install::entries_of(id);
    to_delete.push(config::game_config_path(id));
    to_delete.push(paths::logs().join(format!("{id}.log")));
    to_delete.push(paths::logs().join(format!("{id}.log.old")));
    if let Ok(icons) = std::fs::read_dir(paths::icons()) {
        to_delete.extend(icons.flatten().map(|e| e.path()).filter(|p| {
            p.file_name().is_some_and(|n| n.to_string_lossy().starts_with(&format!("{id}--")))
        }));
    }
    for f in to_delete {
        let _ = std::fs::remove_file(f);
    }
    install::refresh_desktop_database();
    Ok(saved)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_entries_after_the_game() {
        let named = |exe: &str| entry_name(&Game { id: "x".into(), exe: exe.into(), prefix: "/x".into(), name: "Foo".into() });
        assert_eq!(named("/spiele/Hades/x64/Hades.exe"), "Hades");
        assert_eq!(named("/tmp/foo.exe"), "Foo");
    }
}
