//! Symbol in der Kontrollleiste, solange ein Programm läuft.
//!
//! Öffnet kein Fenster und lädt keine Oberfläche, braucht also kaum Speicher.
//! Gibt es keine Kontrollleiste mit Symbolen, beendet es sich einfach.

use std::io::BufRead;
use std::process::{Command, ExitCode};

use ksni::blocking::TrayMethods;
use ksni::menu::{MenuItem, StandardItem};

use crate::{Args, german, pick};

struct Tray {
    /// Angezeigter Titel, z.B. "World of Warcraft (über Battle.net)"
    name: String,
    /// Spiel, das gerade aus einem Launcher läuft (sonst leer)
    game: String,
    id: String,
    tidyplay: String,
    log: String,
    time: String,
    memory: String,
    icon: Vec<ksni::Icon>,
    icon_path: String,
    own_icon: String,
}

#[derive(Clone, Copy)]
enum Stop {
    Game,
    All,
    Now,
}

impl Tray {
    /// Neuer Stand von tidyplay: Titel, Laufzeit, RAM, Spiel, Icon – durch Tabs getrennt.
    fn apply(&mut self, line: &str) {
        let mut fields = line.split('\t').map(str::to_string);
        let mut next = || fields.next().unwrap_or_default();
        (self.name, self.time, self.memory, self.game) = (next(), next(), next(), next());
        let icon = Some(next()).filter(|i| !i.is_empty()).unwrap_or_else(|| self.own_icon.clone());
        if icon != self.icon_path {
            self.icon = load_icon(&icon).into_iter().collect();
            self.icon_path = icon;
        }
    }

    /// Beendet im Hintergrund; bleibt ein Fenster offen, gibt es einen Hinweis.
    fn stop(&self, what: Stop) {
        let name = if matches!(what, Stop::Game) { self.game.clone() } else { self.name.clone() };
        let (program, id) = (self.tidyplay.clone(), self.id.clone());
        std::thread::spawn(move || {
            let mut c = Command::new(&program);
            c.args(["stop", &id]);
            match what {
                Stop::Game => drop(c.arg("--game")),
                Stop::Now => drop(c.arg("--force")),
                Stop::All => {}
            }
            let closed = c.status().is_ok_and(|s| s.success());
            if !closed && let Ok(me) = std::env::current_exe() {
                let title = if german() { format!("„{name}“ ist noch offen") } else { format!("“{name}” is still open") };
                let text = pick(
                    "Vielleicht fragt das Programm, ob es speichern soll. Sieh dort kurz nach. \
                     Mit „Sofort beenden“ im Menü des Symbols geht ungespeicherter Fortschritt verloren.",
                    "The program may be asking whether to save. Please have a look there. \
                     Choosing “Quit immediately” in the tray menu loses any unsaved progress.",
                );
                let _ = Command::new(me).args(["error", "--name", &title, "--text", text]).status();
            }
        });
    }
}

impl ksni::Tray for Tray {
    // Auch ein Linksklick öffnet das Menü – es gibt sonst nichts zu tun.
    const MENU_ON_ACTIVATE: bool = true;

    fn id(&self) -> String {
        format!("tidyplay-{}", self.id)
    }

    fn title(&self) -> String {
        self.name.clone()
    }

    fn icon_name(&self) -> String {
        if self.icon.is_empty() { "applications-games".into() } else { String::new() }
    }

    fn icon_pixmap(&self) -> Vec<ksni::Icon> {
        self.icon.clone()
    }

    fn tool_tip(&self) -> ksni::ToolTip {
        ksni::ToolTip { title: self.name.clone(), description: format!("{}<br/>{}", self.time, self.memory), ..Default::default() }
    }

    fn menu(&self) -> Vec<MenuItem<Self>> {
        // Nicht ausgegraut, damit Name und RAM gut lesbar sind. Ein Klick tut nichts.
        let info = |label: &str| StandardItem { label: label.replace('_', "__"), ..Default::default() }.into();
        let mut items = vec![
            info(&self.name),
            info(&self.time),
            info(&self.memory),
            MenuItem::Separator,
            StandardItem {
                label: pick("Protokoll öffnen", "Open log").into(),
                icon_name: "text-x-log".into(),
                activate: Box::new(|t: &mut Self| {
                    if let Ok(mut child) = Command::new("xdg-open").arg(&t.log).spawn() {
                        std::thread::spawn(move || child.wait());
                    }
                }),
                ..Default::default()
            }
            .into(),
            MenuItem::Separator,
        ];
        let mut stop = |label: String, icon: &str, what: Stop| {
            items.push(
                StandardItem {
                    label: label.replace('_', "__"),
                    icon_name: icon.into(),
                    activate: Box::new(move |t: &mut Self| t.stop(what)),
                    ..Default::default()
                }
                .into(),
            );
        };
        if self.game.is_empty() {
            stop(pick("Beenden", "Quit").into(), "application-exit", Stop::All);
            stop(pick("Sofort beenden (ohne Speichern)", "Quit immediately (without saving)").into(), "process-stop", Stop::Now);
        } else {
            let only = if german() { format!("Nur {} beenden", self.game) } else { format!("Quit only {}", self.game) };
            stop(only, "window-close", Stop::Game);
            stop(pick("Alles beenden", "Quit everything").into(), "application-exit", Stop::All);
            stop(pick("Alles sofort beenden (ohne Speichern)", "Quit everything immediately (without saving)").into(), "process-stop", Stop::Now);
        }
        items
    }
}

/// Lädt das Programm-Icon und verkleinert es auf Leistengröße.
fn load_icon(path: &str) -> Option<ksni::Icon> {
    let image = image::ImageReader::open(path).ok()?.with_guessed_format().ok()?.decode().ok()?;
    let image = image.resize(64, 64, image::imageops::FilterType::Triangle).into_rgba8();
    let (width, height) = (image.width() as i32, image.height() as i32);
    let mut data = image.into_raw();
    for pixel in data.chunks_exact_mut(4) {
        pixel.rotate_right(1); // RGBA -> ARGB
    }
    Some(ksni::Icon { width, height, data })
}

pub fn run(args: &Args) -> ExitCode {
    let text = |key: &str| args.get(key).to_string();
    let tray = Tray {
        name: text("--name"),
        id: text("--id"),
        tidyplay: text("--tidyplay"),
        log: text("--log"),
        game: String::new(),
        time: pick("Wird gestartet …", "Starting …").into(),
        memory: String::new(),
        icon: load_icon(&text("--icon")).into_iter().collect(),
        icon_path: text("--icon"),
        own_icon: text("--icon"),
    };
    let handle = match tray.spawn() {
        Ok(handle) => handle,
        Err(e) => {
            eprintln!("tidyplay-ui: {}: {e}", pick("kein Symbol in der Kontrollleiste möglich", "cannot show a tray icon"));
            return ExitCode::FAILURE;
        }
    };
    for line in std::io::stdin().lock().lines().map_while(Result::ok) {
        handle.update(|t: &mut Tray| t.apply(&line));
    }
    handle.shutdown().wait();
    ExitCode::SUCCESS
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_icon_to_argb() {
        let path = std::env::temp_dir().join(format!("tidyplay-icon-{}.png", std::process::id()));
        image::RgbaImage::from_pixel(128, 128, image::Rgba([10, 20, 30, 255])).save(&path).unwrap();
        let icon = load_icon(path.to_str().unwrap()).unwrap();
        std::fs::remove_file(&path).unwrap();
        assert_eq!((icon.width, icon.height, icon.data.len()), (64, 64, 64 * 64 * 4));
        assert_eq!(icon.data[..4], [255, 10, 20, 30]);
        assert!(load_icon("/gibt/es/nicht.png").is_none());
    }
}
