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
        }
    }

    pub fn moment(&mut self) {}
    pub fn until(&self) -> Option<Instant> {
        None
    }
    pub fn over(&mut self) {}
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
