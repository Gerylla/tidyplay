//! Symbol in der Kontrollleiste, solange ein Programm läuft.
//!
//! Öffnet kein Fenster und lädt keine Oberfläche, braucht also kaum Speicher.
//! Gibt es keine Kontrollleiste mit Symbolen, beendet es sich einfach.

use std::io::BufRead;
use std::process::{Command, ExitCode};

use ksni::blocking::TrayMethods;
use ksni::menu::{MenuItem, StandardItem};

use crate::Args;

struct Tray {
    name: String,
    id: String,
    tidyplay: String,
    log: String,
    status: String,
    icon: Vec<ksni::Icon>,
}

impl Tray {
    /// Beendet im Hintergrund; bleibt ein Fenster offen, gibt es einen Hinweis.
    fn stop(&self, force: bool) {
        let (tidyplay, id, name) = (self.tidyplay.clone(), self.id.clone(), self.name.clone());
        std::thread::spawn(move || {
            let mut c = Command::new(&tidyplay);
            c.args(["stop", &id]);
            if force {
                c.arg("--force");
            }
            let closed = c.status().is_ok_and(|s| s.success());
            if !closed && let Ok(me) = std::env::current_exe() {
                let _ = Command::new(me)
                    .args(["error", "--name", &format!("„{name}“ ist noch offen")])
                    .args(["--text", "Vielleicht fragt das Programm, ob es speichern soll. Sieh dort kurz nach. \
                                      Mit „Sofort beenden“ im Menü des Symbols geht ungespeicherter Fortschritt verloren."])
                    .status();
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
        ksni::ToolTip { title: self.name.clone(), description: self.status.clone(), ..Default::default() }
    }

    fn menu(&self) -> Vec<MenuItem<Self>> {
        let info = |label: &str| StandardItem { label: label.replace('_', "__"), enabled: false, ..Default::default() }.into();
        vec![
            info(&self.name),
            info(&self.status),
            MenuItem::Separator,
            StandardItem {
                label: "Protokoll öffnen".into(),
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
            StandardItem {
                label: "Beenden".into(),
                icon_name: "application-exit".into(),
                activate: Box::new(|t: &mut Self| t.stop(false)),
                ..Default::default()
            }
            .into(),
            StandardItem {
                label: "Sofort beenden (ohne Speichern)".into(),
                icon_name: "process-stop".into(),
                activate: Box::new(|t: &mut Self| t.stop(true)),
                ..Default::default()
            }
            .into(),
        ]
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
        status: "Wird gestartet …".into(),
        icon: load_icon(&text("--icon")).into_iter().collect(),
    };
    let handle = match tray.spawn() {
        Ok(handle) => handle,
        Err(e) => {
            eprintln!("tidyplay-ui: kein Symbol in der Kontrollleiste möglich: {e}");
            return ExitCode::FAILURE;
        }
    };
    for line in std::io::stdin().lock().lines().map_while(Result::ok) {
        handle.update(|t: &mut Tray| t.status = line);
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
