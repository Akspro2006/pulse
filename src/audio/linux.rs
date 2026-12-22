//! Linux: the speakers' sound, the volume and the microphone's mute switch, through the
//! PulseAudio tools (`parec`, `pactl`), which PipeWire answers just the same. What is captured
//! is the monitor of the default output, never the microphone.

use std::io::{BufRead, BufReader, Read};
use std::os::fd::AsRawFd;
use std::os::unix::process::CommandExt;
use std::process::{Child, ChildStdout, Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Mutex, Once};
use std::time::Duration;

/// Counts changes of the default output, so a capture knows to start over on the new one.
static OUTPUT: AtomicU32 = AtomicU32::new(0);

pub struct Capture {
    pub rate: f32,
    child: Child,
    out: ChildStdout,
    /// bytes of a sample pair that arrived only in part
    rest: Vec<u8>,
    output: u32,
}

fn dies_with_us(c: &mut Command) -> &mut Command {
    unsafe {
        c.pre_exec(|| {
            libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGTERM);
            Ok(())
        })
    }
}

impl Capture {
    pub fn open() -> Result<Self, String> {
        watch();
        let output = OUTPUT.load(Ordering::Relaxed);
        let mut cmd = Command::new("parec");
        cmd.args(["-d", "@DEFAULT_MONITOR@", "--raw", "--format=float32le", "--rate=48000", "--channels=2", "--latency-msec=20", "--client-name=Pulse", "--stream-name=Audio lighting"]);
        let mut child = dies_with_us(cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()))
            .spawn()
            .map_err(|e| format!("parec: {e} (it is in the pulseaudio-utils package)"))?;
        let out = child.stdout.take().unwrap();
        unsafe {
            let fd = out.as_raw_fd();
            libc::fcntl(fd, libc::F_SETFL, libc::fcntl(fd, libc::F_GETFL) | libc::O_NONBLOCK);
        }
        Ok(Capture { rate: 48000.0, child, out, rest: Vec::new(), output })
    }

    /// Hands over every sample that has arrived (both channels mixed). True if anything did,
    /// silence included; Err when the stream broke or the default output changed.
    pub fn read(&mut self, sample: &mut dyn FnMut(f32)) -> Result<bool, ()> {
        if self.output != OUTPUT.load(Ordering::Relaxed) {
            return Err(());
        }
        let mut any = false;
        let mut b = [0u8; 8192];
        loop {
            match self.out.read(&mut b) {
                Ok(0) => return Err(()),
                Ok(n) => {
                    any = true;
                    self.rest.extend_from_slice(&b[..n]);
                    let whole = self.rest.len() / 8 * 8;
                    for p in self.rest[..whole].chunks_exact(8) {
                        let f = |i: usize| f32::from_le_bytes(p[i..i + 4].try_into().unwrap());
                        sample((f(0) + f(4)) * 0.5);
                    }
                    self.rest.drain(..whole);
                }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => return Ok(any),
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
                Err(_) => return Err(()),
            }
        }
    }
}

impl Drop for Capture {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

// ---------------------------------------------------------------------- volume and mutes
#[derive(Clone, Default)]
struct Mixer {
    /// output volume (0-100) and mute
    speaker: Option<(u8, bool)>,
    mic_muted: Option<bool>,
    sink: String,
}

static MIXER: Mutex<Option<Mixer>> = Mutex::new(None);

fn pactl(args: &[&str]) -> Option<String> {
    let o = Command::new("pactl").args(args).env("LC_ALL", "C").stderr(Stdio::null()).output().ok()?;
    o.status.success().then(|| String::from_utf8_lossy(&o.stdout).into_owned())
}

/// "Volume: front-left: 29491 /  45% / -20.81 dB, ..." -> 45
fn percent(s: &str) -> Option<u8> {
    let end = s.find('%')?;
    s[..end].rsplit(|c: char| !c.is_ascii_digit()).next()?.parse::<u32>().ok().map(|v| v.min(100) as u8)
}

fn look() {
    let muted = |s: String| s.contains("yes");
    let speaker = pactl(&["get-sink-volume", "@DEFAULT_SINK@"]).and_then(|s| percent(&s)).map(|v| (v, pactl(&["get-sink-mute", "@DEFAULT_SINK@"]).map(muted).unwrap_or(false)));
    let mic_muted = pactl(&["get-source-mute", "@DEFAULT_SOURCE@"]).map(muted);
    let sink = pactl(&["info"]).and_then(|s| s.lines().find_map(|l| l.strip_prefix("Default Sink: ").map(str::to_string))).unwrap_or_default();
    let mut m = MIXER.lock().unwrap();
    if m.as_ref().is_some_and(|m| m.sink != sink) {
        OUTPUT.fetch_add(1, Ordering::Relaxed);
    }
    *m = Some(Mixer { speaker, mic_muted, sink });
}

/// Follows the sound server's own change reports, so nothing is asked while nothing changes.
fn watch() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        let _ = std::thread::Builder::new().name("mixer".into()).spawn(|| {
            let mut told = false;
            loop {
                let mut cmd = Command::new("pactl");
                cmd.arg("subscribe").env("LC_ALL", "C").stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
                match dies_with_us(&mut cmd).spawn() {
                    Ok(mut child) => {
                        look();
                        let out = child.stdout.take().unwrap();
                        for l in BufReader::new(out).lines().map_while(Result::ok) {
                            // "Event 'change' on sink #47"; streams starting and stopping don't matter
                            if l.contains("on sink #") || l.contains("on source #") || l.contains("on server") {
                                look();
                            }
                        }
                        let _ = child.kill();
                        let _ = child.wait();
                    }
                    Err(e) if !told => {
                        crate::log(&format!("volume and microphone: pactl: {e} (it is in the pulseaudio-utils package)"));
                        told = true;
                    }
                    Err(_) => {}
                }
                *MIXER.lock().unwrap() = None;
                std::thread::sleep(Duration::from_secs(10));
            }
        });
    });
}

/// Whether the default microphone is muted (None: no microphone).
pub fn mic_muted() -> Option<bool> {
    watch();
    MIXER.lock().unwrap().as_ref()?.mic_muted
}

/// Mutes the default microphone, or puts it back on.
pub fn mute_mic(mute: bool) {
    if pactl(&["set-source-mute", "@DEFAULT_SOURCE@", if mute { "1" } else { "0" }]).is_some() {
        if let Some(m) = MIXER.lock().unwrap().as_mut() {
            m.mic_muted = Some(mute);
        }
    }
}

/// Output volume (0-100) and mute.
pub fn speaker() -> Option<(u8, bool)> {
    watch();
    MIXER.lock().unwrap().as_ref()?.speaker
}

/// Sets the output volume and / or mute.
pub fn ask_volume(volume: Option<u8>, mute: Option<bool>) {
    if let Some(v) = volume {
        pactl(&["set-sink-volume", "@DEFAULT_SINK@", &format!("{}%", v.min(100))]);
    }
    if let Some(m) = mute {
        pactl(&["set-sink-mute", "@DEFAULT_SINK@", if m { "1" } else { "0" }]);
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn volume_text() {
        assert_eq!(super::percent("Volume: front-left: 29491 /  45% / -20.81 dB,   front-right: 29491 /  45%"), Some(45));
        assert_eq!(super::percent("Volume: mono: 98304 / 150% / 10.57 dB"), Some(100));
        assert_eq!(super::percent("nothing"), None);
    }
}
