//! Linux: frame rate of the app in front, from the X server's own report of each finished
//! frame (the Present extension's CompleteNotify, for the front window and the windows inside
//! it). Vulkan, OpenGL and Proton games all go through it, on X11 and, through XWayland, on
//! Wayland. Only frame times are read; nothing is put into the game.
//! Not covered: games that draw straight to Wayland, and NVIDIA's driver on a real X11 session,
//! which doesn't use Present for OpenGL. Those show no frame rate.

use super::{BUCKETS, Sample};
use crate::desktop::{self, x11};
use std::collections::HashMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use x11rb::connection::Connection;
use x11rb::protocol::xproto::ConnectionExt as _;
use x11rb::protocol::{Event, present};

struct Src {
    frames: u32,
    last_us: u64,
    hist: Vec<u32>,
}

#[derive(Default)]
struct Watched {
    pid: u32,
    /// each window counted on its own; the busiest is the game's picture
    by_window: HashMap<u32, Src>,
    since: Option<Instant>,
}

static WATCHED: Mutex<Option<Watched>> = Mutex::new(None);
static RUN: AtomicBool = AtomicBool::new(false);

pub fn start() -> bool {
    if RUN.swap(true, Ordering::SeqCst) {
        return true;
    }
    let _ = std::thread::Builder::new().name("fps".into()).spawn(|| {
        while RUN.load(Ordering::Relaxed) {
            if watch().is_none() {
                std::thread::sleep(Duration::from_secs(10)); // no X server, or it went away
            }
        }
    });
    true
}

pub fn stop() {
    RUN.store(false, Ordering::Relaxed);
}

/// The window and everything inside it (Wine draws into a child window).
fn tree(x: &x11::X, w: u32) -> Vec<u32> {
    let mut all = vec![w];
    let mut i = 0;
    while i < all.len() && all.len() < 32 {
        if let Some(t) = x.conn.query_tree(all[i]).ok().and_then(|c| c.reply().ok()) {
            all.extend(t.children);
        }
        i += 1;
    }
    all.truncate(32);
    all
}

fn watch() -> Option<()> {
    let x = x11::connect()?;
    let c = &x.conn;
    present::query_version(c, 1, 2).ok()?.reply().ok()?;
    let mut front = 0u32;
    let mut picked: HashMap<u32, u32> = HashMap::new(); // window -> our event id for it
    let mut looked = Instant::now() - Duration::from_secs(5);
    while RUN.load(Ordering::Relaxed) {
        if looked.elapsed() >= Duration::from_secs(1) {
            looked = Instant::now();
            let win = desktop::active().filter(|w| w.x11 != 0 && (cfg!(test) || w.pid != std::process::id()));
            let (id, pid) = win.map(|w| (w.x11, w.pid)).unwrap_or((0, 0));
            if id != front {
                front = id;
                for (w, e) in picked.drain() {
                    let _ = present::select_input(c, e, w, present::EventMask::NO_EVENT);
                }
                *WATCHED.lock().unwrap() = (id != 0).then(|| Watched { pid, since: Some(Instant::now()), ..Default::default() });
            }
            if id != 0 {
                for w in tree(&x, id) {
                    if !picked.contains_key(&w) {
                        let e = c.generate_id().ok()?;
                        // a window may close at any moment: such errors just arrive as events
                        present::select_input(c, e, w, present::EventMask::COMPLETE_NOTIFY).ok()?;
                        picked.insert(w, e);
                    }
                }
            }
            c.flush().ok()?;
        }
        while let Some(ev) = c.poll_for_event().ok()? {
            let Event::PresentCompleteNotify(e) = ev else { continue };
            if e.kind != present::CompleteKind::PIXMAP || !picked.contains_key(&e.window) {
                continue;
            }
            if let Some(w) = WATCHED.lock().unwrap().as_mut() {
                let s = w.by_window.entry(e.window).or_insert_with(|| Src { frames: 0, last_us: 0, hist: vec![0; BUCKETS] });
                s.frames += 1;
                if s.last_us > 0 && e.ust > s.last_us {
                    s.hist[(((e.ust - s.last_us) / 1000) as usize).min(BUCKETS - 1)] += 1;
                }
                s.last_us = e.ust;
            }
        }
        // sleep until the X server has something, at most until the next look at the front window
        use std::os::fd::AsRawFd;
        let mut p = libc::pollfd { fd: c.stream().as_raw_fd(), events: libc::POLLIN, revents: 0 };
        let left = Duration::from_secs(1).saturating_sub(looked.elapsed());
        unsafe { libc::poll(&mut p, 1, left.as_millis() as i32 + 1) };
        // a busy game: gather a few frames per wake-up
        std::thread::sleep(Duration::from_millis(if picked.is_empty() { 0 } else { 15 }));
    }
    Some(())
}

/// Frames `pid` drew since the last call, as a rate and a frame-time histogram.
pub fn take(pid: u32) -> Option<Sample> {
    let mut g = WATCHED.lock().unwrap();
    let w = g.as_mut().filter(|w| w.pid == pid && pid != 0)?;
    let now = Instant::now();
    let secs = w.since.replace(now).map(|t| now.duration_since(t).as_secs_f32()).unwrap_or(1.0).max(0.2);
    let best = w.by_window.values().max_by_key(|s| s.frames).filter(|s| s.frames >= 2).map(|s| Sample { fps: s.frames as f32 / secs, hist: s.hist.clone() });
    for s in w.by_window.values_mut() {
        s.frames = 0;
        s.hist.iter_mut().for_each(|h| *h = 0);
    }
    best
}
