//! Linux: played through PulseAudio's or ALSA's own player. The desktop's sound is switched off
//! while Pulse runs, the way the freedesktop sound theme rules offer: an own file called
//! "power-plug.disabled" beside the theme's "power-plug.oga".

use super::{Msg, RATE};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::Sender;
use std::time::{Duration, Instant};

#[derive(Default)]
pub struct Player {
    child: Option<Child>,
}

impl Player {
    pub fn play(&mut self, samples: &[i16]) {
        if let Some(mut c) = self.child.take() {
            let _ = c.kill();
            let _ = c.wait();
        }
        if samples.is_empty() {
            return;
        }
        let rate = RATE.to_string();
        let pulse = format!("--rate={rate}");
        let ways: [(&str, &[&str]); 2] = [
            ("pacat", &["--playback", "--raw", "--format=s16le", &pulse, "--channels=2", "--latency-msec=40", "--client-name=Pulse", "--stream-name=Charging sound"]),
            ("aplay", &["-q", "-t", "raw", "-f", "S16_LE", "-r", &rate, "-c", "2"]),
        ];
        let data: Vec<u8> = samples.iter().flat_map(|s| s.to_le_bytes()).collect();
        for (prog, args) in ways {
            let Ok(mut c) = Command::new(prog).args(args).stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null()).spawn() else { continue };
            if let Some(mut pipe) = c.stdin.take() {
                // the player takes the sound as it plays: don't wait for it here
                std::thread::spawn(move || {
                    let _ = pipe.write_all(&data);
                });
            }
            self.child = Some(c);
            return;
        }
        crate::log("charging sounds: neither pacat nor aplay is here");
    }
}

/// The charger's switch in /sys, looked at three times a second.
pub fn follow(tx: Sender<Msg>) {
    let _ = std::thread::Builder::new().name("charger".into()).spawn(move || {
        let mut was = None;
        loop {
            let now = crate::stats::power().on_ac;
            if was != Some(now) {
                was = Some(now);
                if tx.send(Msg::Power(now)).is_err() {
                    return;
                }
            }
            std::thread::sleep(Duration::from_millis(330));
        }
    });
}

const EVENTS: [&str; 2] = ["power-plug", "power-unplug"];
/// What Pulse's own files say, so it never removes someone else's.
const OURS: &str = "Switched off by Pulse while its charging sounds are on. Safe to delete.\n";

pub struct Quiet {
    home: Option<PathBuf>,
}

impl Quiet {
    pub fn new(real: bool) -> Self {
        let home = std::env::var_os("XDG_DATA_HOME").map(PathBuf::from).filter(|p| p.is_absolute()).or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")));
        Quiet { home: home.filter(|_| real).map(|h| h.join("sounds")) }
    }

    pub fn set(&mut self, on: bool) {
        if let Some(h) = &self.home {
            silence(h, Path::new("/usr/share/sounds"), on);
            touch(h);
            cinnamon(&h.with_file_name("pulse-acer-cinnamon-sounds"), on, &gsettings);
        }
    }

    pub fn moment(&mut self) {}
    pub fn until(&self) -> Option<Instant> {
        None
    }
    pub fn tick(&mut self) {}
    pub fn over(&mut self) {}
}

/// The desktops' sound library remembers which file it played for an event, and looks again only
/// when the date of the "sounds" folder itself is newer: a file made and removed there moves it.
fn touch(own: &Path) {
    let f = own.join(".pulse-acer");
    if own.is_dir() && std::fs::write(&f, "").is_ok() {
        let _ = std::fs::remove_file(f);
    }
}

/// Runs `gsettings` and gives what it printed, if it worked.
fn gsettings(args: &[&str]) -> Option<String> {
    let o = Command::new("gsettings").args(args).stderr(Stdio::null()).output().ok()?;
    o.status.success().then(|| String::from_utf8_lossy(&o.stdout).trim().to_string())
}

/// Linux Mint's desktop plays its charger sounds from its own settings, not from the sound
/// theme. `note` remembers which of the two Pulse switched off, so only those come back.
fn cinnamon(note: &Path, on: bool, run: &dyn Fn(&[&str]) -> Option<String>) {
    const GROUP: &str = "org.cinnamon.sounds";
    if on {
        let mut ours = std::fs::read_to_string(note).unwrap_or_default();
        for key in ["plug-enabled", "unplug-enabled"] {
            if run(&["get", GROUP, key]).as_deref() == Some("true") {
                if !ours.lines().any(|l| l == key) {
                    ours += &format!("{key}\n");
                }
                // noted first: a Pulse cut off right here still gives it back
                if std::fs::write(note, &ours).is_ok() {
                    run(&["set", GROUP, key, "false"]);
                }
            }
        }
    } else if let Ok(ours) = std::fs::read_to_string(note) {
        for key in ours.lines().filter(|k| matches!(*k, "plug-enabled" | "unplug-enabled")) {
            run(&["set", GROUP, key, "true"]);
        }
        let _ = std::fs::remove_file(note);
    }
}

fn silence(own: &Path, system: &Path, on: bool) {
    let themes = |p: &Path| std::fs::read_dir(p).into_iter().flatten().flatten().filter(|e| e.path().is_dir()).map(|e| e.file_name()).collect::<Vec<_>>();
    if on {
        for t in themes(system) {
            for e in EVENTS {
                let there = ["oga", "ogg", "wav"].iter().any(|x| system.join(&t).join("stereo").join(format!("{e}.{x}")).exists());
                let dir = own.join(&t).join("stereo");
                let f = dir.join(format!("{e}.disabled"));
                if there && !f.exists() && std::fs::create_dir_all(&dir).is_ok() {
                    let _ = std::fs::write(f, OURS);
                }
            }
        }
        return;
    }
    for t in themes(own) {
        let dir = own.join(&t).join("stereo");
        for e in EVENTS {
            let f = dir.join(format!("{e}.disabled"));
            if std::fs::read_to_string(&f).is_ok_and(|s| s == OURS) {
                let _ = std::fs::remove_file(f);
            }
        }
        // only if nothing else is in them
        let _ = std::fs::remove_dir(&dir);
        let _ = std::fs::remove_dir(own.join(&t));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cinnamon_gets_back_what_it_had() {
        use std::cell::RefCell;
        let note = std::env::temp_dir().join(format!("pulse-cinnamon-{}", std::process::id()));
        // the person had switched the unplug sound off already
        let set = RefCell::new(std::collections::HashMap::from([("plug-enabled".to_string(), "true".to_string()), ("unplug-enabled".into(), "false".into())]));
        let run = |a: &[&str]| {
            if a[0] == "set" {
                set.borrow_mut().insert(a[2].into(), a[3].into());
            }
            set.borrow().get(a[2]).cloned()
        };
        let is = |k: &str| set.borrow()[k] == "true";
        cinnamon(&note, true, &run);
        cinnamon(&note, true, &run); // a second start without a proper end
        assert!(!is("plug-enabled") && !is("unplug-enabled"));
        cinnamon(&note, false, &run);
        assert!(is("plug-enabled") && !is("unplug-enabled") && !note.exists());
        // another desktop: nothing there, nothing noted
        cinnamon(&note, true, &|_| None);
        assert!(!note.exists());
    }

    /// Asks the library GNOME, KDE and MATE play their sounds with (GitHub Actions, with a sound
    /// server): the charger's sound is found, then refused as switched off, then found again.
    #[test]
    fn desktop_library_obeys() {
        if std::env::var_os("PULSE_TEST_CANBERRA").is_none() {
            return;
        }
        type Create = unsafe extern "C" fn(*mut *mut libc::c_void) -> i32;
        type Play = unsafe extern "C" fn(*mut libc::c_void, u32, ...) -> i32;
        type Destroy = unsafe extern "C" fn(*mut libc::c_void) -> i32;
        let play = |event: &std::ffi::CStr| unsafe {
            let lib = libc::dlopen(c"libcanberra.so.0".as_ptr(), libc::RTLD_NOW);
            assert!(!lib.is_null(), "no libcanberra");
            let create: Create = std::mem::transmute(libc::dlsym(lib, c"ca_context_create".as_ptr()));
            let play: Play = std::mem::transmute(libc::dlsym(lib, c"ca_context_play".as_ptr()));
            let destroy: Destroy = std::mem::transmute(libc::dlsym(lib, c"ca_context_destroy".as_ptr()));
            let mut c = std::ptr::null_mut();
            assert_eq!(create(&mut c), 0);
            let r = play(c, 1u32, c"event.id".as_ptr(), event.as_ptr(), std::ptr::null::<libc::c_char>());
            destroy(c);
            r
        };
        let own = PathBuf::from(std::env::var_os("XDG_DATA_HOME").expect("a data folder of its own")).join("sounds");
        let all = || [c"power-plug", c"power-unplug", c"bell"].map(play);
        // the library looks at the folder's date every ten seconds
        let set = |on| {
            std::thread::sleep(Duration::from_secs(2));
            silence(&own, Path::new("/usr/share/sounds"), on);
            touch(&own);
            std::thread::sleep(Duration::from_secs(11));
        };
        assert_eq!(all(), [0, 0, 0]);
        set(true);
        assert_eq!(all(), [-16, -16, 0]); // CA_ERROR_DISABLED, and only for the charger
        set(false);
        assert_eq!(all(), [0, 0, 0]);
        set(true);
        assert_eq!(all(), [-16, -16, 0]);
        set(false);
    }

    #[test]
    fn silences_and_gives_back() {
        let d = std::env::temp_dir().join(format!("pulse-sounds-{}", std::process::id()));
        let (own, sys) = (d.join("own"), d.join("sys"));
        for (t, f) in [("freedesktop", "power-plug.oga"), ("ocean", "power-unplug.oga"), ("other", "bell.oga")] {
            std::fs::create_dir_all(sys.join(t).join("stereo")).unwrap();
            std::fs::write(sys.join(t).join("stereo").join(f), "x").unwrap();
        }
        // the person's own file stays, whatever Pulse does
        std::fs::create_dir_all(own.join("ocean/stereo")).unwrap();
        std::fs::write(own.join("ocean/stereo/power-unplug.disabled"), "mine").unwrap();
        silence(&own, &sys, true);
        assert!(own.join("freedesktop/stereo/power-plug.disabled").exists());
        assert!(!own.join("freedesktop/stereo/power-unplug.disabled").exists() && !own.join("other").exists());
        silence(&own, &sys, false);
        assert!(!own.join("freedesktop").exists());
        assert_eq!(std::fs::read_to_string(own.join("ocean/stereo/power-unplug.disabled")).unwrap(), "mine");
        std::fs::remove_dir_all(&d).unwrap();
    }
}
