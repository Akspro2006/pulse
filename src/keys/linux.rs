//! Linux: keys through evdev.
//!
//! Reading /dev/input needs rights that would let any program of yours read everything you
//! type, so Pulse doesn't ask for them. Instead a small helper runs as a system service
//! (`pulse --key-helper`, packaging/linux/pulse-acer-keys.service, locked down: no network, no
//! home folders, input devices only). It watches the keys and tells Pulse only what Pulse
//! needs, over a socket the "pulse-acer" group can open:
//!   z N   a key in light zone N (0-3) was pressed (only while the Typing effect runs)
//!   a     something was pressed or moved (at most twice a second), for "off when idle"
//!   s X   one of Pulse's own shortcuts: o, p, e or k with Ctrl and the left Alt
//!   l     the key that opens Pulse
//!   k N   the code of the key pressed while "Teach the key" listens; everyday keys never count
//! Which key was typed never leaves the helper and is never kept or logged.
//!
//! Without the helper (no systemd, or a Pulse that isn't installed) the same code runs
//! inside Pulse if this account may read the input devices anyway.

use super::{BLOCK_WIN, KeyEvent, LAUNCH_BLOCK, LAUNCH_VK, LEARN_LIGHT, LEARNING, LIGHT_KEYS, LOCK_POPUP, SHORTCUTS, Shortcut, zone_of};
use std::collections::HashSet;
use std::ffi::CString;
use std::io::{Read, Write};
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd, RawFd};
use std::os::unix::net::{UnixListener, UnixStream};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::time::{Duration, Instant};

pub const SOCKET: &str = "/run/pulse-acer/keys.sock";

const EV_SYN: u16 = 0;
const EV_KEY: u16 = 1;
const EV_REL: u16 = 2;
const EV_ABS: u16 = 3;
const EV_LED: u16 = 0x11;
const EV_REP: u16 = 0x14;
const KEY_A: usize = 30;
const BTN_MISC: usize = 0x100;
const BTN_TOUCH: usize = 0x14a;
const KEY_BYTES: usize = 0x300 / 8;
/// Names of the virtual keyboards made for the Windows-key lock start like this.
const VIRTUAL: &str = "Pulse virtual";

// ---------------------------------------------------------------------- Pulse's side
static LAST_INPUT: Mutex<Option<Instant>> = Mutex::new(None);
static CONNECTED: AtomicBool = AtomicBool::new(false);

/// Keys are being watched, through the helper or directly.
pub fn available() -> bool {
    CONNECTED.load(Ordering::Relaxed)
}

/// Milliseconds since the last key press or pointer movement, if keys are being watched.
pub fn idle_ms() -> Option<u32> {
    if !available() {
        return None;
    }
    LAST_INPUT.lock().unwrap().map(|t| t.elapsed().as_millis().min(u32::MAX as u128) as u32)
}

/// The files behind the keyboards' Caps, Num and Scroll Lock lights (readable by everyone, no
/// key events needed).
fn lock_lights() -> [Vec<std::path::PathBuf>; 3] {
    let all: Vec<_> = std::fs::read_dir("/sys/class/leds").into_iter().flatten().flatten().map(|e| e.path()).collect();
    ["::capslock", "::numlock", "::scrolllock"].map(|n| all.iter().filter(|p| p.to_string_lossy().ends_with(n)).map(|p| p.join("brightness")).collect())
}

fn lit(files: &[std::path::PathBuf]) -> bool {
    files.iter().any(|f| std::fs::read_to_string(f).is_ok_and(|v| v.trim() != "0"))
}

pub fn caps_on() -> bool {
    lit(&lock_lights()[0])
}

/// Reports the lock keys for the pop-up, while it is wanted.
fn watch_locks(tx: Sender<KeyEvent>) {
    let mut files = lock_lights();
    let mut was: Option<[bool; 3]> = None;
    let mut turn = 0u32;
    loop {
        if !LOCK_POPUP.load(Ordering::Relaxed) {
            was = None;
            std::thread::sleep(Duration::from_secs(1));
            continue;
        }
        // keyboards come and go
        turn += 1;
        if turn % 25 == 0 {
            let new = lock_lights();
            if new != files {
                files = new;
                was = None;
            }
        }
        let now: [bool; 3] = std::array::from_fn(|i| lit(&files[i]));
        for i in 0..3 {
            if was.is_some_and(|w| w[i] != now[i]) && tx.send(KeyEvent::Lock(i as u8, now[i])).is_err() {
                return;
            }
        }
        was = Some(now);
        std::thread::sleep(Duration::from_millis(150));
    }
}

/// Whether this account can read a keyboard's event device by itself.
fn may_read_devices() -> bool {
    event_paths().iter().any(|p| Device::open(p).is_some_and(|d| d.keyboard))
}

pub fn start(tx: Sender<KeyEvent>) {
    let locks = tx.clone();
    let _ = std::thread::Builder::new().name("locks".into()).spawn(move || watch_locks(locks));
    let _ = std::thread::Builder::new().name("keys".into()).spawn(move || {
        let mut told = false;
        loop {
            let stream = match UnixStream::connect(SOCKET) {
                Ok(s) => Some(s),
                Err(_) if may_read_devices() => UnixStream::pair().ok().map(|(mine, theirs)| {
                    let _ = std::thread::Builder::new().name("keys-evdev".into()).spawn(move || session(theirs));
                    mine
                }),
                Err(e) => {
                    if !told {
                        crate::log(&format!("keys: no helper ({e}) and no access to the input devices"));
                        told = true;
                    }
                    None
                }
            };
            if let Some(s) = stream {
                crate::log("keys: watching");
                told = false;
                *LAST_INPUT.lock().unwrap() = Some(Instant::now());
                CONNECTED.store(true, Ordering::Relaxed);
                client(s, &tx);
                CONNECTED.store(false, Ordering::Relaxed);
            }
            std::thread::sleep(Duration::from_secs(5));
        }
    });
}

/// KEY_PROG1: what the NitroSense / PredatorSense key is called, by systemd's hardware database
/// for some models and by packaging/linux/61-pulse-acer.hwdb for the rest.
const APP_KEY: u32 = 148;

/// The key that opens Pulse: the one taught by hand, else the NitroSense key itself, unless
/// that is left to switch power modes.
fn launch_key(taught: u32, opens_pulse: bool) -> u32 {
    match taught {
        0 if opens_pulse => APP_KEY,
        k => k,
    }
}

/// What Pulse wants watched, as one line.
fn wanted() -> String {
    let on = |b: &AtomicBool| b.load(Ordering::Relaxed) as u8;
    let launch = launch_key(LAUNCH_VK.load(Ordering::Relaxed), crate::acpi::KEY_OPENS_PULSE.load(Ordering::Relaxed));
    format!(
        "typing={} shortcuts={} launch={} launchblock={} blockwin={} learn={} lightup={} lightdown={}\n",
        on(&crate::fx::TYPING_ON),
        on(&SHORTCUTS),
        launch,
        on(&LAUNCH_BLOCK),
        on(&BLOCK_WIN),
        on(&LEARNING),
        LIGHT_KEYS[0].load(Ordering::Relaxed),
        LIGHT_KEYS[1].load(Ordering::Relaxed)
    )
}

fn client(mut s: UnixStream, tx: &Sender<KeyEvent>) {
    let _ = s.set_read_timeout(Some(Duration::from_millis(250)));
    let mut sent = String::new();
    let mut buf = Vec::new();
    let mut chunk = [0u8; 256];
    loop {
        let want = wanted();
        if want != sent {
            if s.write_all(want.as_bytes()).is_err() {
                return;
            }
            sent = want;
        }
        match s.read(&mut chunk) {
            Ok(0) => return,
            Ok(n) => buf.extend_from_slice(&chunk[..n]),
            Err(e) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut | std::io::ErrorKind::Interrupted) => continue,
            Err(_) => return,
        }
        while let Some(i) = buf.iter().position(|b| *b == b'\n') {
            let line: Vec<u8> = buf.drain(..=i).collect();
            let line = String::from_utf8_lossy(&line);
            let mut w = line.split_whitespace();
            let (kind, arg) = (w.next().unwrap_or(""), w.next().unwrap_or(""));
            let ev = match kind {
                "a" => {
                    *LAST_INPUT.lock().unwrap() = Some(Instant::now());
                    None
                }
                "z" => {
                    if let Some(h) = arg.parse::<usize>().ok().and_then(|z| crate::fx::KEY_HITS.get(z)) {
                        h.fetch_add(1, Ordering::Relaxed);
                    }
                    None
                }
                "l" => {
                    if matches!(LAUNCH_VK.load(Ordering::Relaxed), 0 | APP_KEY) {
                        super::app_key_now();
                    }
                    Some(KeyEvent::Launch(crate::hold::heard()))
                }
                "b" => Some(KeyEvent::Backlight(arg == "1")),
                "s" => match arg {
                    "o" => Some(KeyEvent::Overlay),
                    "p" => Some(KeyEvent::Shortcut(Shortcut::PowerMode)),
                    "e" => Some(KeyEvent::Shortcut(Shortcut::Effect)),
                    "k" => Some(KeyEvent::Shortcut(Shortcut::Lights)),
                    "w" => Some(KeyEvent::Wheel),
                    _ => None,
                },
                "k" => arg.parse::<u32>().ok().filter(|_| LEARNING.swap(false, Ordering::Relaxed)).map(|c| match LEARN_LIGHT.load(Ordering::Relaxed) {
                    0 => KeyEvent::Learned(c, 0),
                    l => KeyEvent::LearnedLight(l == 1, c),
                }),
                _ => None,
            };
            if let Some(ev) = ev {
                if tx.send(ev).is_err() {
                    return;
                }
            }
        }
        if buf.len() > 4096 {
            return; // not our helper
        }
    }
}

// ---------------------------------------------------------------------- the helper
/// `pulse --key-helper`: the system service. One session per connected Pulse.
pub fn helper() -> i32 {
    let _ = std::fs::remove_file(SOCKET);
    let l = match UnixListener::bind(SOCKET) {
        Ok(l) => l,
        Err(e) => {
            eprintln!("pulse key helper: {SOCKET}: {e}");
            return 1;
        }
    };
    // the service runs with the pulse-acer group; the folder is the group's too
    use std::os::unix::fs::PermissionsExt;
    let _ = std::fs::set_permissions(SOCKET, std::fs::Permissions::from_mode(0o660));
    for s in l.incoming().flatten() {
        let _ = std::thread::Builder::new().name("client".into()).spawn(move || session(s));
    }
    0
}

#[derive(Clone, Default, Debug, PartialEq)]
struct Config {
    typing: bool,
    shortcuts: bool,
    launch: u32,
    launchblock: bool,
    blockwin: bool,
    learn: bool,
    /// keyboard light keys taught by hand: brighter, dimmer
    light: [u32; 2],
}

impl Config {
    fn parse(line: &str) -> Self {
        let mut c = Config::default();
        // never an everyday key: asking for those one by one would tell what is typed
        let special = |v: &str| v.parse::<u16>().ok().filter(|k| !ordinary(*k)).unwrap_or(0) as u32;
        for w in line.split_whitespace() {
            let Some((k, v)) = w.split_once('=') else { continue };
            let on = v == "1";
            match k {
                "typing" => c.typing = on,
                "shortcuts" => c.shortcuts = on,
                "launch" => c.launch = special(v),
                "lightup" => c.light[0] = special(v),
                "lightdown" => c.light[1] = special(v),
                "launchblock" => c.launchblock = on,
                "blockwin" => c.blockwin = on,
                "learn" => c.learn = on,
                _ => {}
            }
        }
        c
    }
}

/// What a key event means for Pulse, and whether the desktop should still get it (only
/// matters while the keyboard is held for the Windows-key lock).
#[derive(Default)]
struct Keys {
    down: HashSet<u16>,
}

const L_CTRL: u16 = 29;
const R_CTRL: u16 = 97;
const L_SHIFT: u16 = 42;
const R_SHIFT: u16 = 54;
const L_ALT: u16 = 56;
/// KEY_KBDILLUMDOWN / UP: Fn + keyboard light, named per model by systemd's hardware database
const KBD_DIMMER: u16 = 229;
const KBD_BRIGHTER: u16 = 230;

impl Keys {
    /// `value`: 1 down, 0 up, 2 repeating. Appends messages for Pulse to `out`; false: keep
    /// the key from the desktop.
    fn event(&mut self, code: u16, value: i32, cfg: &mut Config, out: &mut String) -> bool {
        let modifier = matches!(code, L_CTRL | R_CTRL | L_SHIFT | R_SHIFT | L_ALT);
        if modifier {
            if value == 0 { self.down.remove(&code) } else { self.down.insert(code) };
        }
        let press = value == 1;
        let taught = (0..2).find(|i| cfg.light[*i] != 0 && cfg.light[*i] == code as u32);
        if matches!(code, KBD_DIMMER | KBD_BRIGHTER) || taught.is_some() && !cfg.learn {
            if value != 0 {
                out.push_str(if taught.map_or(code == KBD_BRIGHTER, |i| i == 0) { "b 1\n" } else { "b 0\n" });
            }
            return true;
        }
        if press && cfg.typing && (code as usize) < BTN_MISC {
            let (scan, ext) = set1(code);
            out.push_str(&format!("z {}\n", zone_of(scan, ext)));
        }
        if cfg.learn && !ordinary(code) && (code as usize) < BTN_MISC {
            if press {
                cfg.learn = false;
                out.push_str(&format!("k {code}\n"));
            }
            return false;
        }
        if cfg.launch != 0 && code as u32 == cfg.launch {
            // repeats too: they tell a held key from a tapped one (hold.rs)
            if value != 0 {
                out.push_str("l\n");
            }
            return !cfg.launchblock;
        }
        let held = |c: u16| self.down.contains(&c);
        // the left Alt is required, so AltGr+E and the like still type
        let combo = (held(L_CTRL) || held(R_CTRL)) && held(L_ALT) && !held(L_SHIFT) && !held(R_SHIFT);
        let which = match code {
            24 => "o",
            25 if cfg.shortcuts => "p",
            18 if cfg.shortcuts => "e",
            37 if cfg.shortcuts => "k",
            17 if cfg.shortcuts => "w",
            _ => "",
        };
        if combo && !which.is_empty() && value != 0 {
            if press {
                out.push_str(&format!("s {which}\n"));
            }
            return false;
        }
        !(cfg.blockwin && matches!(code, 125..=127))
    }
}

/// Settings may only name a special key as the one that opens Pulse.
pub fn ordinary_key(code: u32) -> bool {
    u16::try_from(code).map_or(true, ordinary)
}

/// Keys every keyboard has; never taken as "the key that opens Pulse".
fn ordinary(code: u16) -> bool {
    matches!(code, 0..=88 | 96..=111 | 117 | 119 | 121 | 125..=127)
}

/// evdev code -> PC scan code (set 1) and its "extended" flag, as Windows reports them. The
/// two agree up to F12; only the extended keys moved.
fn set1(code: u16) -> (u32, bool) {
    match code {
        96 => (0x1C, true),
        97 => (0x1D, true),
        98 => (0x35, true),
        99 => (0x37, true),
        100 => (0x38, true),
        102 => (0x47, true),
        103 => (0x48, true),
        104 => (0x49, true),
        105 => (0x4B, true),
        106 => (0x4D, true),
        107 => (0x4F, true),
        108 => (0x50, true),
        109 => (0x51, true),
        110 => (0x52, true),
        111 => (0x53, true),
        125 => (0x5B, true),
        126 => (0x5C, true),
        127 => (0x5D, true),
        c => (c as u32, false),
    }
}

// ---------------------------------------------------------------------- devices
const fn ioc(dir: u64, kind: u8, nr: u64, size: usize) -> u64 {
    dir << 30 | (size as u64) << 16 | (kind as u64) << 8 | nr
}
const R: u64 = 2;
const W: u64 = 1;

fn event_paths() -> Vec<std::path::PathBuf> {
    let mut v: Vec<_> = std::fs::read_dir("/dev/input")
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().starts_with("event"))
        .map(|e| e.path())
        .collect();
    v.sort();
    v
}

fn open(path: &std::path::Path, flags: i32) -> Option<OwnedFd> {
    use std::os::unix::ffi::OsStrExt;
    let c = CString::new(path.as_os_str().as_bytes()).ok()?;
    let fd = unsafe { libc::open(c.as_ptr(), flags | libc::O_NONBLOCK | libc::O_CLOEXEC) };
    (fd >= 0).then(|| unsafe { OwnedFd::from_raw_fd(fd) })
}

fn bit(map: &[u8], n: usize) -> bool {
    map.get(n / 8).is_some_and(|b| b >> (n % 8) & 1 == 1)
}

struct Device {
    path: std::path::PathBuf,
    fd: OwnedFd,
    keys: Vec<u8>,
    /// has letters
    keyboard: bool,
    /// a mouse or touchpad: only "something moved" is taken from it
    pointer: bool,
    /// the stand-in the desktop reads while this keyboard is held (Windows-key lock)
    stand_in: Option<OwnedFd>,
}

impl Device {
    fn open(path: &std::path::Path) -> Option<Device> {
        let fd = open(path, libc::O_RDWR).or_else(|| open(path, libc::O_RDONLY))?;
        let get = |nr: u64, len: usize| -> Vec<u8> {
            let mut b = vec![0u8; len];
            unsafe { libc::ioctl(fd.as_raw_fd(), ioc(R, b'E', nr, len) as _, b.as_mut_ptr()) };
            b
        };
        let name = String::from_utf8_lossy(&get(0x06, 256)).trim_end_matches('\0').to_string();
        if name.starts_with(VIRTUAL) {
            return None;
        }
        let kinds = get(0x20, 4);
        let keys = if bit(&kinds, EV_KEY as usize) { get(0x20 + EV_KEY as u64, KEY_BYTES) } else { vec![0; KEY_BYTES] };
        let pointer = bit(&kinds, EV_REL as usize) || (bit(&kinds, EV_ABS as usize) && bit(&keys, BTN_TOUCH));
        let any_key = (1..BTN_MISC).any(|k| bit(&keys, k));
        if !pointer && !any_key {
            return None;
        }
        Some(Device { path: path.into(), keyboard: bit(&keys, KEY_A), fd, keys, pointer, stand_in: None })
    }

    fn nothing_pressed(&self) -> bool {
        let mut b = [0u8; KEY_BYTES];
        let r = unsafe { libc::ioctl(self.fd.as_raw_fd(), ioc(R, b'E', 0x18, KEY_BYTES) as _, b.as_mut_ptr()) };
        r >= 0 && b.iter().all(|x| *x == 0)
    }

    /// Takes the keyboard for ourselves and gives the desktop a virtual copy of it. Only while
    /// no key is down, or the desktop would see that key as held for ever. If Pulse or the
    /// helper ends for any reason, the kernel gives the keyboard back at once.
    fn hold(&mut self) {
        if self.stand_in.is_some() || !self.keyboard || self.pointer || !self.nothing_pressed() {
            return;
        }
        let Some(ui) = self.make_stand_in() else { return };
        if unsafe { libc::ioctl(self.fd.as_raw_fd(), ioc(W, b'E', 0x90, 4) as _, 1i32) } == 0 {
            self.stand_in = Some(ui);
        }
    }

    fn release(&mut self) {
        if self.stand_in.is_some() && self.nothing_pressed() {
            unsafe { libc::ioctl(self.fd.as_raw_fd(), ioc(W, b'E', 0x90, 4) as _, 0i32) };
            self.stand_in = None;
        }
    }

    fn make_stand_in(&self) -> Option<OwnedFd> {
        let ui = open(std::path::Path::new("/dev/uinput"), libc::O_RDWR)?;
        let set = |nr: u64, v: i32| unsafe { libc::ioctl(ui.as_raw_fd(), ioc(W, b'U', nr, 4) as _, v) };
        for ev in [EV_KEY, EV_REP, EV_LED] {
            set(100, ev as i32);
        }
        for k in 1..KEY_BYTES * 8 {
            if bit(&self.keys, k) {
                set(101, k as i32);
            }
        }
        for led in 0..3 {
            set(105, led);
        }
        // struct uinput_setup: input_id (8 bytes), name[80], ff_effects_max. The copy keeps the
        // real keyboard's id, so the touchpad still knows it is the built-in one.
        let mut setup = [0u8; 92];
        unsafe { libc::ioctl(self.fd.as_raw_fd(), ioc(R, b'E', 0x02, 8) as _, setup.as_mut_ptr()) };
        let name = format!("{VIRTUAL} keyboard");
        setup[8..8 + name.len()].copy_from_slice(name.as_bytes());
        let ok = unsafe { libc::ioctl(ui.as_raw_fd(), ioc(W, b'U', 3, 92) as _, setup.as_ptr()) == 0 && libc::ioctl(ui.as_raw_fd(), ioc(0, b'U', 1, 0) as _) == 0 };
        // give the desktop a moment to find it before keys go there
        std::thread::sleep(Duration::from_millis(200));
        ok.then_some(ui)
    }
}

fn read_events(fd: RawFd) -> Result<Vec<libc::input_event>, ()> {
    const N: usize = 64;
    let size = std::mem::size_of::<libc::input_event>();
    let mut buf: Vec<libc::input_event> = Vec::with_capacity(N);
    let n = unsafe { libc::read(fd, buf.as_mut_ptr() as *mut _, N * size) };
    if n < 0 {
        let e = std::io::Error::last_os_error();
        return if e.kind() == std::io::ErrorKind::WouldBlock { Ok(Vec::new()) } else { Err(()) };
    }
    unsafe { buf.set_len(n as usize / size) };
    Ok(buf)
}

fn write_event(fd: RawFd, e: &libc::input_event) {
    unsafe { libc::write(fd, e as *const _ as *const _, std::mem::size_of::<libc::input_event>()) };
}

/// Watches the devices for one connected Pulse until it goes away.
fn session(mut s: UnixStream) {
    let _ = s.set_nonblocking(true);
    // tells us about keyboards plugged in later
    let watch = unsafe {
        let fd = libc::inotify_init1(libc::IN_NONBLOCK | libc::IN_CLOEXEC);
        if fd >= 0 {
            libc::inotify_add_watch(fd, c"/dev/input".as_ptr(), libc::IN_CREATE | libc::IN_ATTRIB);
        }
        fd
    };
    let mut devices: Vec<Device> = Vec::new();
    let mut rescan = Some(Instant::now());
    let mut cfg = Config::default();
    let mut keys = Keys::default();
    let mut inbox = Vec::new();
    let mut last_active = Instant::now() - Duration::from_secs(5);
    loop {
        if rescan.is_some_and(|t| Instant::now() >= t) {
            rescan = None;
            for p in event_paths() {
                if !devices.iter().any(|d| d.path == p) {
                    devices.extend(Device::open(&p));
                }
            }
        }
        let mut waiting = false;
        for d in &mut devices {
            if cfg.blockwin { d.hold() } else { d.release() }
            waiting |= d.keyboard && !d.pointer && d.stand_in.is_some() != cfg.blockwin;
        }
        let mut fds = vec![
            libc::pollfd { fd: s.as_raw_fd(), events: libc::POLLIN, revents: 0 },
            libc::pollfd { fd: watch, events: libc::POLLIN, revents: 0 },
        ];
        fds.extend(devices.iter().map(|d| libc::pollfd { fd: d.fd.as_raw_fd(), events: libc::POLLIN, revents: 0 }));
        fds.extend(devices.iter().map(|d| libc::pollfd { fd: d.stand_in.as_ref().map_or(-1, |u| u.as_raw_fd()), events: libc::POLLIN, revents: 0 }));
        // asleep until something happens, unless a hold / release or a rescan is due
        let timeout = if waiting || rescan.is_some() { 200 } else { -1 };
        if unsafe { libc::poll(fds.as_mut_ptr(), fds.len() as _, timeout) } < 0 {
            continue;
        }
        if fds[0].revents != 0 {
            let mut b = [0u8; 512];
            match s.read(&mut b) {
                Ok(0) => break,
                Ok(n) => inbox.extend_from_slice(&b[..n]),
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {}
                Err(_) => break,
            }
            while let Some(i) = inbox.iter().position(|b| *b == b'\n') {
                let line: Vec<u8> = inbox.drain(..=i).collect();
                cfg = Config::parse(&String::from_utf8_lossy(&line));
            }
            if inbox.len() > 4096 {
                break;
            }
        }
        if fds[1].revents != 0 {
            let mut b = [0u8; 4096];
            while unsafe { libc::read(watch, b.as_mut_ptr() as *mut _, b.len()) } > 0 {}
            // its permissions are set a moment after the device appears
            rescan = Some(Instant::now() + Duration::from_millis(400));
        }
        let n = devices.len();
        let mut out = String::new();
        let mut active = false;
        let mut gone = Vec::new();
        for (i, d) in devices.iter().enumerate() {
            // lights the desktop sets on the stand-in (Caps Lock) belong on the real keyboard
            if let Some(ui) = d.stand_in.as_ref().filter(|_| fds[2 + n + i].revents & libc::POLLIN != 0) {
                for e in read_events(ui.as_raw_fd()).unwrap_or_default() {
                    if e.type_ == EV_LED || e.type_ == EV_SYN {
                        write_event(d.fd.as_raw_fd(), &e);
                    }
                }
            }
            if fds[2 + i].revents == 0 {
                continue;
            }
            let Ok(events) = read_events(d.fd.as_raw_fd()) else {
                gone.push(i); // unplugged
                continue;
            };
            for e in &events {
                active |= matches!(e.type_, EV_KEY | EV_REL | EV_ABS);
                let mut pass = true;
                if e.type_ == EV_KEY && !d.pointer {
                    pass = keys.event(e.code, e.value, &mut cfg, &mut out);
                }
                if let Some(ui) = &d.stand_in {
                    // releases always go through; repeats are made by the stand-in itself
                    let key = e.type_ == EV_KEY && e.value != 2 && (pass || e.value == 0);
                    if key || e.type_ == EV_SYN {
                        write_event(ui.as_raw_fd(), e);
                    }
                }
            }
        }
        for i in gone.into_iter().rev() {
            devices.remove(i);
        }
        if active && last_active.elapsed() >= Duration::from_millis(500) {
            last_active = Instant::now();
            out.push_str("a\n");
        }
        if !out.is_empty() {
            match s.write_all(out.as_bytes()) {
                Ok(()) => {}
                // a Pulse that doesn't read: drop the message, never hold up the keyboard
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {}
                Err(_) => break,
            }
        }
    }
    if watch >= 0 {
        unsafe { libc::close(watch) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(cfg: &mut Config, seq: &[(u16, i32)]) -> (String, Vec<bool>) {
        let (mut k, mut out) = (Keys::default(), String::new());
        let pass = seq.iter().map(|(c, v)| k.event(*c, *v, cfg, &mut out)).collect();
        (out, pass)
    }

    #[test]
    fn shortcuts_need_ctrl_and_the_left_alt() {
        let mut c = Config::parse("typing=0 shortcuts=1 launch=0 launchblock=0 blockwin=0 learn=0");
        assert_eq!(run(&mut c, &[(L_CTRL, 1), (L_ALT, 1), (25, 1), (25, 2), (25, 0)]).0, "s p\n");
        assert_eq!(run(&mut c, &[(R_CTRL, 1), (L_ALT, 1), (18, 1)]).0, "s e\n");
        assert_eq!(run(&mut c, &[(L_CTRL, 1), (100, 1), (18, 1)]).0, "", "AltGr");
        assert_eq!(run(&mut c, &[(L_CTRL, 1), (L_ALT, 1), (L_SHIFT, 1), (25, 1)]).0, "", "Shift");
        assert_eq!(run(&mut c, &[(L_CTRL, 1), (L_ALT, 1), (L_ALT, 0), (25, 1)]).0, "", "Alt let go");
        // switched off: only the overlay's stays
        c.shortcuts = false;
        assert_eq!(run(&mut c, &[(L_CTRL, 1), (L_ALT, 1), (25, 1), (24, 1)]).0, "s o\n");
    }

    #[test]
    fn typed_keys_are_never_told() {
        let mut c = Config::parse("shortcuts=1");
        assert_eq!(run(&mut c, &[(30, 1), (30, 0), (48, 1), (28, 1)]).0, "");
        // Typing effect: the zone only
        c.typing = true;
        assert_eq!(run(&mut c, &[(30, 1), (30, 2), (30, 0), (103, 1)]).0, "z 0\nz 3\n");
        // teaching: everyday keys pass by, a special one is told once
        let mut c = Config::parse("learn=1");
        assert_eq!(run(&mut c, &[(30, 1), (28, 1), (125, 1), (148, 1), (148, 0), (149, 1)]).0, "k 148\n");
    }

    #[test]
    fn windows_key_lock() {
        let mut c = Config::parse("blockwin=1");
        let (out, pass) = run(&mut c, &[(125, 1), (127, 1), (30, 1), (L_CTRL, 1)]);
        assert_eq!((out.as_str(), pass), ("", vec![false, false, true, true]));
    }

    #[test]
    fn keyboard_light_keys() {
        let mut c = Config::parse("typing=1 learn=1");
        assert_eq!(run(&mut c, &[(230, 1), (230, 2), (230, 0), (229, 1)]), ("b 1\nb 1\nb 0\n".into(), vec![true; 4]));
    }

    #[test]
    fn taught_light_keys() {
        let mut c = Config::parse("lightup=202 lightdown=203");
        assert_eq!(run(&mut c, &[(202, 1), (202, 0), (203, 1)]), ("b 1\nb 0\n".into(), vec![true; 3]));
        // a letter can't be asked for
        assert_eq!(Config::parse("lightup=30 lightdown=48").light, [0, 0]);
    }

    #[test]
    fn the_key_that_opens_pulse() {
        let mut c = Config::parse("launch=148 launchblock=1");
        let (out, pass) = run(&mut c, &[(148, 1), (148, 2), (148, 0)]);
        assert_eq!((out.as_str(), pass), ("l\nl\n", vec![false; 3]));
        // a letter can't be asked for
        assert_eq!(Config::parse("launch=30").launch, 0);
        // nothing taught: the NitroSense key itself, unless it is left to switch power modes
        assert_eq!([launch_key(0, true), launch_key(0, false), launch_key(202, true)], [APP_KEY, 0, 202]);
        assert!(!ordinary(APP_KEY as u16));
        // it reports no release: the next press counts all the same
        let mut c = Config::parse(&format!("launch={APP_KEY}"));
        assert_eq!(run(&mut c, &[(148, 1), (148, 2), (148, 1), (148, 0)]).0, "l\nl\nl\n");
    }

    /// The real thing, on a machine with /dev/uinput (GitHub Actions, as root): makes a
    /// keyboard, presses keys on it, and checks what arrives. PULSE_TEST_UINPUT=1 runs it.
    #[test]
    fn virtual_keyboard_round_trip() {
        if std::env::var_os("PULSE_TEST_UINPUT").is_none() {
            return;
        }
        let ui = open(std::path::Path::new("/dev/uinput"), libc::O_RDWR).expect("open /dev/uinput");
        let set = |nr: u64, v: i32| unsafe { libc::ioctl(ui.as_raw_fd(), ioc(W, b'U', nr, 4) as _, v) };
        set(100, EV_KEY as i32);
        (1..240).for_each(|k| {
            set(101, k);
        });
        let mut setup = [0u8; 92];
        setup[..2].copy_from_slice(&3u16.to_ne_bytes());
        setup[8..17].copy_from_slice(b"Test keys");
        assert_eq!(unsafe { libc::ioctl(ui.as_raw_fd(), ioc(W, b'U', 3, 92) as _, setup.as_ptr()) }, 0);
        assert_eq!(unsafe { libc::ioctl(ui.as_raw_fd(), ioc(0, b'U', 1, 0) as _) }, 0);
        std::thread::sleep(Duration::from_millis(800));
        let key = |code: u16, value: i32| {
            for (t, c, v) in [(EV_KEY, code, value), (EV_SYN, 0, 0)] {
                let mut e: libc::input_event = unsafe { std::mem::zeroed() };
                (e.type_, e.code, e.value) = (t, c, v);
                write_event(ui.as_raw_fd(), &e);
            }
            std::thread::sleep(Duration::from_millis(30));
        };
        let (mut mine, theirs) = UnixStream::pair().unwrap();
        std::thread::spawn(move || session(theirs));
        mine.set_read_timeout(Some(Duration::from_millis(300))).unwrap();
        let mut w = mine.try_clone().unwrap();
        w.write_all(b"typing=1 shortcuts=1 launch=148 launchblock=0 blockwin=0 learn=0\n").unwrap();
        std::thread::sleep(Duration::from_millis(400));
        for (c, v) in [(30, 1), (30, 0), (L_CTRL, 1), (L_ALT, 1), (24, 1), (24, 0), (L_ALT, 0), (L_CTRL, 0), (148, 1), (148, 0), (229, 1), (229, 0)] {
            key(c, v);
        }
        let mut all = String::new();
        let mut b = [0u8; 512];
        while let Ok(n @ 1..) = mine.read(&mut b) {
            all += &String::from_utf8_lossy(&b[..n]);
        }
        let got = all.lines().filter(|l| *l != "a").collect::<Vec<_>>().join(",");
        assert_eq!(got, "z 0,z 0,z 0,z 2,s o,z 1,l,b 0");
        assert!(all.lines().any(|l| l == "a"));
    }
}
