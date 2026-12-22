//! Linux: a notification was sent. Pulse listens on the session's D-Bus for apps asking the
//! desktop to show one. Only the fact that one was sent is used: its text and sender aren't
//! looked at.

use std::sync::mpsc::Sender;
use std::time::{Duration, Instant};

fn rules() -> Vec<zbus::MatchRule<'static>> {
    [("org.freedesktop.Notifications", "Notify"), ("org.gtk.Notifications", "AddNotification")]
        .into_iter()
        .filter_map(|(i, m)| Some(zbus::MatchRule::builder().msg_type(zbus::message::Type::MethodCall).interface(i).ok()?.member(m).ok()?.build()))
        .collect()
}

fn listen(tx: &Sender<()>) -> zbus::Result<()> {
    let bus = zbus::blocking::Connection::session()?;
    // made before listening starts, so nothing is missed
    let messages = zbus::blocking::MessageIterator::from(&bus);
    zbus::blocking::fdo::MonitoringProxy::new(&bus)?.become_monitor(&rules(), 0)?;
    crate::log("notification watcher: on");
    let mut last = Instant::now() - Duration::from_secs(60);
    for m in messages {
        let m = m?;
        let what = m.header().member().map(|m| m.to_string());
        if !matches!(what.as_deref(), Some("Notify" | "AddNotification")) {
            continue;
        }
        // one flash for a burst
        if last.elapsed() >= Duration::from_secs(4) {
            last = Instant::now();
            if tx.send(()).is_err() {
                return Ok(());
            }
        }
    }
    Ok(())
}

pub fn start(tx: Sender<()>) {
    let _ = std::thread::Builder::new().name("notify".into()).spawn(move || {
        loop {
            if let Err(e) = listen(&tx) {
                crate::log(&format!("notification watcher: {e}"));
            }
            std::thread::sleep(Duration::from_secs(60));
        }
    });
}
