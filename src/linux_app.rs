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

/// True if this is the only Pulse; otherwise the running one opens its window, unless this one
/// was only meant for the tray (started twice at sign-in).
pub(crate) fn single_instance() -> bool {
    let running = if std::env::args().any(|a| a == "--tray") { UnixStream::connect(socket_path()).is_ok() } else { signal_show() };
    if running {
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

/// The installer adds the person to the pulse-acer group, but programs only get a new group
/// after a fresh sign-in, and often not before a restart: the desktop's own helper processes
/// outlive a sign-out. `sg` starts Pulse with it right away. Only for the installed Pulse, and
/// only if that works without a password.
pub(crate) fn join_group() {
    use std::os::unix::process::CommandExt;
    use std::process::{Command, Stdio};
    const MARK: &str = "PULSE_JOINED";
    if std::env::var_os(MARK).is_some() || !crate::sys::installed_copy() || !crate::linux_check::group_waiting() {
        return;
    }
    let group = crate::linux_check::GROUP;
    let works = Command::new("sg").args([group, "-c", "true"]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok_and(|s| s.success());
    if !works {
        crate::log("this session doesn't have the pulse-acer group yet: restart the laptop");
        return;
    }
    crate::log("this session doesn't have the pulse-acer group yet: starting with it");
    let tray = if std::env::args().any(|a| a == "--tray") { " --tray" } else { "" };
    let e = Command::new("sg").args([group, "-c", &format!("exec {}{tray}", crate::sys::INSTALLED)]).env(MARK, "1").exec();
    crate::log(&format!("sg: {e}"));
}

/// Pulse crashed: starts it again in the tray, so the NitroSense key keeps working. Not if it
/// had only just started, which would go round in circles.
pub(crate) fn start_again(since: std::time::Instant) {
    use std::os::unix::process::CommandExt;
    if !crate::sys::installed_copy() || since.elapsed() < Duration::from_secs(60) {
        return;
    }
    let mut c = std::process::Command::new("sh");
    c.args(["-c", &format!("sleep 5; exec {} --tray", crate::sys::INSTALLED)]);
    let _ = c.process_group(0).spawn();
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
