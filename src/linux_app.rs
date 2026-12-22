//! Linux: one Pulse per person. The first Pulse listens on a Unix socket in the runtime
//! directory; starting Pulse again (menu, autostart, terminal) asks it to open its window
//! and exits. Windows does the same with a named mutex and event (main.rs).

use std::io::{Read, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::time::Duration;

fn socket_path() -> PathBuf {
    match std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from).filter(|p| p.is_absolute()) {
        Some(d) => d.join("pulse-acer.sock"),
        None => std::env::temp_dir().join(format!("pulse-acer-{}.sock", unsafe { libc::getuid() })),
    }
}

/// Asks the running Pulse to open its window. False if none answers.
fn signal_show() -> bool {
    let Ok(mut c) = UnixStream::connect(socket_path()) else { return false };
    let _ = c.set_write_timeout(Some(Duration::from_secs(2)));
    c.write_all(b"show\n").is_ok()
}

/// True if this is the only Pulse; otherwise the running one opens its window.
pub(crate) fn single_instance() -> bool {
    if signal_show() {
        return false;
    }
    let path = socket_path();
    let _ = std::fs::remove_file(&path); // left over from a Pulse that didn't exit cleanly
    let listener = match UnixListener::bind(&path) {
        Ok(l) => l,
        Err(e) => {
            crate::log(&format!("single instance socket {}: {e}", path.display()));
            return true; // run anyway, just without the "open the window" hand-over
        }
    };
    let _ = std::thread::Builder::new()
        .name("instance".into())
        .spawn(move || {
            for mut c in listener.incoming().flatten() {
                let mut buf = [0u8; 8];
                let _ = c.set_read_timeout(Some(Duration::from_secs(2)));
                if c.read(&mut buf).is_ok_and(|n| buf[..n].starts_with(b"show")) {
                    let _ = slint::invoke_from_event_loop(|| {
                        crate::with_app(crate::open_window);
                    });
                }
            }
        });
    true
}

/// Ends every other Pulse process of this person; `same_path_too` also ends ones started from
/// this very file.
pub(crate) fn close_other_pulses(same_path_too: bool) {
    let me = std::env::current_exe().ok().and_then(|p| p.canonicalize().ok());
    let (my_pid, my_uid) = (std::process::id(), unsafe { libc::getuid() });
    for e in std::fs::read_dir("/proc").into_iter().flatten().flatten() {
        let Some(pid) = e.file_name().to_str().and_then(|n| n.parse::<u32>().ok()) else { continue };
        if pid == my_pid {
            continue;
        }
        // only our own processes: /proc/PID/exe can only be read for those anyway
        let Ok(exe) = std::fs::read_link(e.path().join("exe")) else { continue };
        let owner = std::fs::read_to_string(e.path().join("status"))
            .ok()
            .and_then(|s| s.lines().find(|l| l.starts_with("Uid:")).and_then(|l| l.split_whitespace().nth(1)).and_then(|v| v.parse::<u32>().ok()));
        if owner != Some(my_uid) {
            continue;
        }
        let name = exe.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
        let same = me.as_ref().is_some_and(|m| exe.canonicalize().ok().as_ref() == Some(m));
        // exactly "pulse": never PulseAudio ("pulseaudio") or anything else that starts alike
        if name == "pulse" && (same_path_too || !same) {
            crate::log(&format!("closing the older Pulse running from {}", exe.display()));
            unsafe {
                libc::kill(pid as i32, libc::SIGTERM);
            }
        }
    }
}

/// The program file was replaced since this Pulse started (by the updater or the installer).
pub(crate) fn updated() -> bool {
    std::fs::read_link("/proc/self/exe").is_ok_and(|p| p.to_string_lossy().ends_with(" (deleted)")) && new_file().is_some()
}

/// Where the replaced program was, if there is a new one now.
fn new_file() -> Option<PathBuf> {
    let p = std::fs::read_link("/proc/self/exe").ok()?;
    let p = PathBuf::from(p.to_string_lossy().trim_end_matches(" (deleted)"));
    p.is_file().then_some(p)
}

/// Turns this process into the new version, in the tray.
pub(crate) fn restart() {
    use std::os::unix::process::CommandExt;
    if let Some(p) = new_file() {
        let e = std::process::Command::new(p).arg("--tray").exec();
        crate::log(&format!("starting the new version: {e}"));
    }
}
