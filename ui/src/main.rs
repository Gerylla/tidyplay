//! tidyplay-ui – die optionalen Fenster zu tidyplay.
//!
//! Bewusst dumm: bekommt alles über Argumente und stdin, antwortet über stdout
//! und kennt weder Prefixe noch Proton. Es läuft nur, solange ein Fenster offen ist.

mod tray;

use std::collections::HashMap;
use std::io::BufRead;
use std::process::{Command, ExitCode};
use std::rc::Rc;

use slint::{ComponentHandle, Global, ModelRc, SharedString, VecModel};

slint::include_modules!();

#[derive(Default)]
struct Args {
    values: HashMap<String, String>,
    flags: Vec<String>,
    games: Vec<(String, String)>,
}

impl Args {
    fn parse(args: impl Iterator<Item = String>) -> Self {
        let mut out = Args::default();
        let mut args = args;
        while let Some(a) = args.next() {
            match a.as_str() {
                "--first" | "--installer" => out.flags.push(a),
                "--game" => {
                    if let Some((id, name)) = args.next().as_deref().and_then(|g| g.split_once('=')) {
                        out.games.push((id.into(), name.into()));
                    }
                }
                _ => {
                    if let Some(v) = args.next() {
                        out.values.insert(a, v);
                    }
                }
            }
        }
        out
    }

    fn get(&self, key: &str) -> SharedString {
        self.values.get(key).map(|s| s.as_str().into()).unwrap_or_default()
    }

    fn has(&self, flag: &str) -> bool {
        self.flags.iter().any(|f| f == flag)
    }
}

fn main() -> ExitCode {
    let mut args = std::env::args().skip(1);
    let mode = args.next().unwrap_or_default();
    let args = Args::parse(args);
    if mode == "tray" {
        return tray::run(&args);
    }
    let result = match mode.as_str() {
        "splash" => splash(&args),
        "ask" => ask(&args),
        "error" => error(&args),
        "uninstall" => uninstall(&args),
        _ => {
            eprintln!(
                "{}",
                pick(
                    "tidyplay-ui wird von tidyplay gestartet und hat keine eigenen Befehle.",
                    "tidyplay-ui is started by tidyplay and has no commands of its own.",
                )
            );
            return ExitCode::from(2);
        }
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("tidyplay-ui: {e}");
            ExitCode::FAILURE
        }
    }
}

/// Die Sprache legt tidyplay fest und gibt sie als Umgebungsvariable mit.
fn german() -> bool {
    std::env::var("TIDYPLAY_LANG").is_ok_and(|l| l == "de")
}

fn pick(de: &'static str, en: &'static str) -> &'static str {
    if german() { de } else { en }
}

/// Setzt die Sprache und verknüpft das Fenster mit tidyplay-open.desktop, von dort
/// kommt das Icon. Letzteres geht erst, wenn das erste Fenster angelegt ist.
fn prepare<'a, W: ComponentHandle>(window: &'a W)
where
    Language<'a>: Global<'a, W>,
{
    window.global::<Language>().set_german(german());
    let _ = slint::set_xdg_app_id("tidyplay-open");
}

fn splash(args: &Args) -> Result<(), slint::PlatformError> {
    let window = SplashWindow::new()?;
    prepare(&window);
    window.set_name(args.get("--name"));
    window.set_step(pick("Wird vorbereitet …", "Getting ready …").into());
    window.set_first(args.has("--first"));

    window.on_hide_window(|| {
        let _ = slint::quit_event_loop();
    });
    let (tidyplay, id) = (args.get("--tidyplay"), args.get("--id"));
    let weak = window.as_weak();
    window.on_cancel(move || {
        if let Some(w) = weak.upgrade() {
            w.set_stopping(true);
        }
        let _ = Command::new(tidyplay.as_str()).args(["stop", id.as_str(), "--force"]).spawn();
    });

    // Jede Zeile ist ein neuer Status, Ende der Eingabe schließt das Fenster.
    let weak = window.as_weak();
    std::thread::spawn(move || {
        for line in std::io::stdin().lock().lines().map_while(Result::ok) {
            let _ = weak.upgrade_in_event_loop(move |w| w.set_step(line.into()));
        }
        let _ = slint::invoke_from_event_loop(|| {
            let _ = slint::quit_event_loop();
        });
    });
    window.run()
}

fn ask(args: &Args) -> Result<(), slint::PlatformError> {
    let window = AskWindow::new()?;
    prepare(&window);
    window.set_name(args.get("--name"));
    window.set_file(args.get("--file"));
    window.set_installer(args.has("--installer"));
    let names: Vec<SharedString> = args.games.iter().map(|(_, n)| n.into()).collect();
    window.set_games(ModelRc::from(Rc::new(VecModel::from(names))));

    window.on_cancel(|| {
        let _ = slint::quit_event_loop();
    });
    let weak = window.as_weak();
    let games = args.games.clone();
    window.on_start(move || {
        let Some(w) = weak.upgrade() else { return };
        match games.get(w.get_selected().max(0) as usize) {
            Some((id, _)) if w.get_existing() => println!("in {id}"),
            _ => println!("own"),
        }
        let _ = slint::quit_event_loop();
    });
    window.run()
}

fn uninstall(args: &Args) -> Result<(), slint::PlatformError> {
    let window = UninstallWindow::new()?;
    prepare(&window);
    window.set_name(args.get("--name"));
    window.set_message(args.get("--text"));
    window.on_cancel(|| {
        let _ = slint::quit_event_loop();
    });
    let weak = window.as_weak();
    window.on_remove(move || {
        let Some(w) = weak.upgrade() else { return };
        println!("{}", if w.get_keep() { "delete keep" } else { "delete" });
        let _ = slint::quit_event_loop();
    });
    window.run()
}

fn error(args: &Args) -> Result<(), slint::PlatformError> {
    let window = ErrorWindow::new()?;
    prepare(&window);
    window.set_name(args.get("--name"));
    window.set_message(args.get("--text"));
    let log = args.get("--log");
    window.set_has_log(!log.is_empty());
    window.on_show_log(move || {
        let _ = Command::new("xdg-open").arg(log.as_str()).spawn();
    });
    window.on_done(|| {
        let _ = slint::quit_event_loop();
    });
    window.run()
}

#[cfg(test)]
mod tests {
    use super::*;
    use i_slint_backend_testing::ElementHandle;

    /// Der Text in der Auswahl trägt dieselbe Beschriftung, gesucht ist das Feld mit Zustand.
    fn choice(w: &AskWindow, label: &str) -> ElementHandle {
        ElementHandle::find_by_accessible_label(w, label)
            .find(|e| e.accessible_role() == Some(i_slint_backend_testing::AccessibleRole::RadioButton))
            .unwrap_or_else(|| panic!("{label} fehlt"))
    }

    fn click(w: &AskWindow, label: &str) {
        choice(w, label).invoke_accessible_default_action();
    }

    fn checked(w: &AskWindow, label: &str) -> bool {
        choice(w, label).accessible_checked().unwrap_or(false)
    }

    #[test]
    fn choices_exclude_each_other() {
        const OWN: &str = "Standalone program";
        const EXISTING: &str = "Belongs to something installed (patch, DLC)";
        i_slint_backend_testing::init_no_event_loop();
        let w = AskWindow::new().unwrap();
        w.set_games(ModelRc::from(Rc::new(VecModel::from(vec!["Battle.net".into()]))));
        assert!(checked(&w, OWN) && !checked(&w, EXISTING));
        click(&w, EXISTING);
        assert!(w.get_existing() && !checked(&w, OWN) && checked(&w, EXISTING));
        assert_eq!(w.get_selected(), 0);
        click(&w, OWN);
        click(&w, EXISTING);
        click(&w, OWN);
        assert!(!w.get_existing() && checked(&w, OWN) && !checked(&w, EXISTING));

        w.global::<Language>().set_german(true);
        assert!(checked(&w, "Eigenständiges Programm"));
    }

    #[test]
    fn parses_arguments() {
        let a = Args::parse(["--name", "X", "--installer", "--game", "id-1=A=B"].map(String::from).into_iter());
        assert_eq!(a.get("--name"), "X");
        assert!(a.has("--installer"));
        assert_eq!(a.games, [("id-1".to_string(), "A=B".to_string())]);
    }
}
