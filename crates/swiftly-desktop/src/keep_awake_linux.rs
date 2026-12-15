//! Keeps the screen from idling while a title plays (Linux): an idle inhibitor through the XDG desktop portal
//! (`org.freedesktop.portal.Inhibit`), else the older `org.freedesktop.ScreenSaver` of KDE and GNOME. The D-Bus calls
//! run on a worker thread, so the window's event loop never waits for the session bus. Nothing is held while paused,
//! after the end, or once the app is gone (dropping the connection releases the inhibitor).

use std::collections::HashMap;
use std::io;
use std::sync::mpsc;
use std::thread;

use zbus::blocking::Connection;
use zbus::zvariant::{OwnedObjectPath, Value};

/// Follows playback; the request is held exactly while `update(true)` was the last call.
#[derive(Default)]
pub(crate) struct KeepAwake {
    gate: Gate,
    worker: Option<mpsc::Sender<bool>>,
}

impl KeepAwake {
    /// Called on every turn of the event loop; only a change of `playing` reaches the bus.
    #[allow(clippy::unnecessary_wraps)]
    pub(crate) fn update(&mut self, playing: bool) -> io::Result<()> {
        if let Some(change) = self.gate.step(playing) {
            let tx = self.worker.get_or_insert_with(spawn_worker);
            let _ = tx.send(change);
        }
        Ok(())
    }
}

/// Passes a value on only when it differs from the last one.
#[derive(Default)]
struct Gate {
    last: bool,
}

impl Gate {
    fn step(&mut self, playing: bool) -> Option<bool> {
        (playing != std::mem::replace(&mut self.last, playing)).then_some(playing)
    }
}

enum Held {
    Portal(OwnedObjectPath),
    ScreenSaver(u32),
}

const REASON: &str = "Playing a video";

fn spawn_worker() -> mpsc::Sender<bool> {
    let (tx, rx) = mpsc::channel::<bool>();
    let _ = thread::Builder::new()
        .name("keep-awake".into())
        .spawn(move || {
            let conn = match Connection::session() {
                Ok(c) => c,
                Err(e) => {
                    eprintln!(
                        "swiftly-desktop: no session bus, the screen may sleep while playing: {e}"
                    );
                    return;
                }
            };
            let mut held: Option<Held> = None;
            for playing in rx {
                if playing && held.is_none() {
                    held = acquire(&conn);
                } else if !playing && let Some(h) = held.take() {
                    release(&conn, h);
                }
            }
            if let Some(h) = held.take() {
                release(&conn, h);
            }
        });
    tx
}

fn acquire(conn: &Connection) -> Option<Held> {
    let mut options: HashMap<&str, Value<'_>> = HashMap::new();
    options.insert("reason", Value::from(REASON));
    // Flag 8: the session may not go idle (the screen stays on).
    let portal = conn.call_method(
        Some("org.freedesktop.portal.Desktop"),
        "/org/freedesktop/portal/desktop",
        Some("org.freedesktop.portal.Inhibit"),
        "Inhibit",
        &("", 8_u32, options),
    );
    if let Ok(reply) = portal
        && let Ok(path) = reply.body().deserialize::<OwnedObjectPath>()
    {
        return Some(Held::Portal(path));
    }
    for (path, interface) in [
        (
            "/org/freedesktop/ScreenSaver",
            "org.freedesktop.ScreenSaver",
        ),
        ("/ScreenSaver", "org.freedesktop.ScreenSaver"),
    ] {
        let reply = conn.call_method(
            Some("org.freedesktop.ScreenSaver"),
            path,
            Some(interface),
            "Inhibit",
            &("Swiftly Player", REASON),
        );
        if let Ok(reply) = reply
            && let Ok(cookie) = reply.body().deserialize::<u32>()
        {
            return Some(Held::ScreenSaver(cookie));
        }
    }
    eprintln!(
        "swiftly-desktop: could not inhibit the idle screen (no portal, no ScreenSaver service)"
    );
    None
}

fn release(conn: &Connection, held: Held) {
    match held {
        Held::Portal(path) => {
            let _ = conn.call_method(
                Some("org.freedesktop.portal.Desktop"),
                path.as_str(),
                Some("org.freedesktop.portal.Request"),
                "Close",
                &(),
            );
        }
        Held::ScreenSaver(cookie) => {
            let _ = conn.call_method(
                Some("org.freedesktop.ScreenSaver"),
                "/org/freedesktop/ScreenSaver",
                Some("org.freedesktop.ScreenSaver"),
                "UnInhibit",
                &(cookie,),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Gate;

    #[test]
    fn only_a_change_reaches_the_bus() {
        let mut g = Gate::default();
        assert_eq!(g.step(false), None);
        assert_eq!(g.step(true), Some(true));
        assert_eq!(g.step(true), None);
        assert_eq!(g.step(false), Some(false));
        assert_eq!(g.step(false), None);
    }
}
