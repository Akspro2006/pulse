//! KDE Plasma on Wayland: KWin runs a few lines of script for Pulse, which report the open
//! windows (process, class, id) and the one in front over D-Bus whenever that changes. KWin
//! forgets the script when Pulse ends or KWin restarts; nothing is installed.

use super::Win;
use std::sync::Mutex;

const NAME: &str = "org.pulse_acer.Pulse";
const SCRIPT: &str = "pulse-acer-windows";

static WINDOWS: Mutex<Option<Vec<(Win, bool)>>> = Mutex::new(None);

const WATCH: &str = r#"
function all() { return workspace.windowList ? workspace.windowList() : workspace.clientList(); }
function send() {
    var front = workspace.activeWindow || workspace.activeClient || null;
    var out = all().filter(function (w) { return w.pid > 0 && (w.normalWindow || w === front); }).map(function (w) {
        return { pid: w.pid, cls: String(w.resourceClass), id: String(w.internalId), x11: Number(w.windowId || 0), on: w === front };
    });
    callDBus("org.pulse_acer.Pulse", "/Windows", "org.pulse_acer.Windows", "Update", JSON.stringify(out));
}
[workspace.windowActivated || workspace.clientActivated,
 workspace.windowAdded || workspace.clientAdded,
 workspace.windowRemoved || workspace.clientRemoved].forEach(function (s) { if (s) { s.connect(send); } });
send();
"#;

struct Windows;

#[zbus::interface(name = "org.pulse_acer.Windows")]
impl Windows {
    fn update(&self, list: String) {
        if let Some(l) = super::parse_list(&list) {
            *WINDOWS.lock().unwrap() = Some(l);
        }
    }
}

pub fn active() -> Option<Win> {
    WINDOWS.lock().unwrap().as_ref()?.iter().find(|(_, on)| *on).map(|(w, _)| w.clone())
}

pub fn windows() -> Option<Vec<Win>> {
    Some(WINDOWS.lock().unwrap().as_ref()?.iter().map(|(w, _)| w.clone()).collect())
}

/// Loads a script into KWin and runs it.
fn run(bus: &zbus::blocking::Connection, name: &str, code: &str) -> Result<(), String> {
    let e = |e: zbus::Error| e.to_string();
    let dir = std::env::var_os("XDG_RUNTIME_DIR").map(std::path::PathBuf::from).ok_or("no runtime folder")?;
    let file = dir.join(format!("{name}.js"));
    std::fs::write(&file, code).map_err(|e| e.to_string())?;
    let scripting = ("org.kde.KWin", "/Scripting", "org.kde.kwin.Scripting");
    let _ = bus.call_method(Some(scripting.0), scripting.1, Some(scripting.2), "unloadScript", &(name,));
    let r = bus.call_method(Some(scripting.0), scripting.1, Some(scripting.2), "loadScript", &(file.to_string_lossy().as_ref(), name)).map_err(e)?;
    let id: i32 = r.body().deserialize().map_err(|e| e.to_string())?;
    if id < 0 {
        return Err("KWin didn't take the script".into());
    }
    // Plasma 6, then Plasma 5
    let mut last = String::new();
    for path in [format!("/Scripting/Script{id}"), format!("/{id}")] {
        match bus.call_method(Some("org.kde.KWin"), path.as_str(), Some("org.kde.kwin.Script"), "run", &()) {
            Ok(_) => return Ok(()),
            Err(x) => last = x.to_string(),
        }
    }
    Err(last)
}

pub fn start() {
    let _ = std::thread::Builder::new().name("kwin".into()).spawn(|| {
        let made = zbus::blocking::connection::Builder::session().and_then(|b| b.name(NAME)).and_then(|b| b.serve_at("/Windows", Windows)).and_then(|b| b.build());
        let bus = match made {
            Ok(b) => b,
            Err(e) => {
                crate::log(&format!("KWin window list: {e}"));
                return;
            }
        };
        let load = |bus: &zbus::blocking::Connection| match run(bus, SCRIPT, WATCH) {
            Ok(()) => crate::log("KWin window list: on"),
            Err(e) => crate::log(&format!("KWin window list: {e}")),
        };
        load(&bus);
        // again whenever KWin restarts
        let Ok(dbus) = zbus::blocking::fdo::DBusProxy::new(&bus) else { return };
        let Ok(changes) = dbus.receive_name_owner_changed_with_args(&[(0, "org.kde.KWin")]) else { return };
        for c in changes {
            if c.args().is_ok_and(|a| a.new_owner().is_some()) {
                std::thread::sleep(std::time::Duration::from_secs(2));
                load(&bus);
            }
        }
    });
}

pub fn close(id: &str) {
    // ids are KWin's own "{uuid}"; anything else has no business in a script
    if !id.chars().all(|c| c.is_ascii_hexdigit() || "{}-".contains(c)) {
        return;
    }
    let code = format!(
        "(workspace.windowList ? workspace.windowList() : workspace.clientList()).forEach(function (w) {{ if (String(w.internalId) === \"{id}\") {{ w.closeWindow(); }} }});"
    );
    if let Some(bus) = super::session_bus() {
        if let Err(e) = run(&bus, "pulse-acer-close", &code) {
            crate::log(&format!("closing a window: {e}"));
        }
    }
}
