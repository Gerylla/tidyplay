//! Fenster der Spielprozesse finden und höflich schließen (X11/XWayland).
//!
//! Proton zeichnet standardmäßig über XWayland, deshalb reicht X11 auch unter
//! Wayland. Ohne X-Server liefert `connect` None – dann greifen Zeitgrenzen.

use x11rb::connection::Connection;
use x11rb::protocol::xproto::{
    Atom, AtomEnum, ClientMessageEvent, ConnectionExt, EventMask, Window,
};
use x11rb::rust_connection::RustConnection;

pub struct Windows {
    conn: RustConnection,
    root: Window,
    client_list: Atom,
    wm_pid: Atom,
    close_window: Atom,
}

impl Windows {
    pub fn connect() -> Option<Self> {
        let (conn, screen) = x11rb::connect(None).ok()?;
        let root = conn.setup().roots.get(screen)?.root;
        let atom = |name: &str| -> Option<Atom> {
            Some(conn.intern_atom(false, name.as_bytes()).ok()?.reply().ok()?.atom)
        };
        let client_list = atom("_NET_CLIENT_LIST")?;
        let wm_pid = atom("_NET_WM_PID")?;
        let close_window = atom("_NET_CLOSE_WINDOW")?;
        Some(Self { conn, root, client_list, wm_pid, close_window })
    }

    fn cardinals(&self, window: Window, property: Atom, kind: AtomEnum) -> Vec<u32> {
        self.conn
            .get_property(false, window, property, kind, 0, 4096)
            .ok()
            .and_then(|c| c.reply().ok())
            .and_then(|r| r.value32().map(|v| v.collect()))
            .unwrap_or_default()
    }

    /// Alle sichtbaren Programmfenster, die zu einem dieser Prozesse gehören.
    pub fn of(&self, pids: &[i32]) -> Vec<Window> {
        self.cardinals(self.root, self.client_list, AtomEnum::WINDOW)
            .into_iter()
            .filter(|w| {
                self.cardinals(*w, self.wm_pid, AtomEnum::CARDINAL)
                    .first()
                    .is_some_and(|pid| pids.contains(&(*pid as i32)))
            })
            .collect()
    }

    /// Wie ein Klick auf das X: Das Spiel darf speichern oder nachfragen.
    pub fn close(&self, window: Window) {
        // data: Zeitstempel (0 = jetzt), Quelle 2 = Benutzeraktion
        let event = ClientMessageEvent::new(32, window, self.close_window, [0u32, 2, 0, 0, 0]);
        let mask = EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY;
        let _ = self.conn.send_event(false, self.root, mask, event);
        let _ = self.conn.flush();
    }
}
