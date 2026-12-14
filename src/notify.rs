//! Rückmeldungen an den Nutzer: Terminal und – wenn vorhanden – Desktop-Benachrichtigung.
//! Beim Start per Doppelklick gibt es kein Terminal, daher ist beides wichtig.

use std::process::{Command, Stdio};

fn send(urgency: &str, title: &str, body: &str) {
    if crate::paths::which("notify-send").is_none() {
        return;
    }
    let _ = Command::new("notify-send")
        .args(["--app-name=tidyplay", "--icon=applications-games", "--urgency", urgency, title, body])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
}

pub fn info(title: &str, body: &str) {
    eprintln!("tidyplay: {title} – {body}");
    send("low", title, body);
}

pub fn warn(title: &str, body: &str) {
    eprintln!("tidyplay: ⚠ {title} – {body}");
    send("normal", title, body);
}

pub fn error(title: &str, body: &str) {
    eprintln!("tidyplay: ✖ {title} – {body}");
    send("critical", title, body);
}
