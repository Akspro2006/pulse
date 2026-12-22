//! Linux: a tiny picture of the screen, two ways.
//!   - X11: the X server shrinks the screen itself, halving it step by step (XRender, on the
//!     graphics card where the driver does that), and only the last ~120x68 is read back.
//!     Nothing is done while the screen doesn't change (Damage extension).
//!   - Wayland: programs may only see the screen through the desktop's own screen-sharing
//!     question (xdg-desktop-portal). It's asked once; the desktop remembers the answer.
//!     PipeWire delivers the picture and GStreamer (gst-launch-1.0) shrinks it.

use crate::desktop::{Desktop, desktop, x11};
use std::collections::HashMap;
use std::io::Read;
use std::os::fd::{AsRawFd, OwnedFd};
use std::os::unix::process::CommandExt;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};
use x11rb::connection::Connection;
use x11rb::protocol::xproto::{ConnectionExt as _, ImageFormat, SubwindowMode};
use x11rb::protocol::{damage, render, xfixes};
use zbus::zvariant::{ObjectPath, OwnedObjectPath, OwnedValue, Value};

type Pixels = Vec<[f32; 3]>;

/// The person said no to the screen-sharing question: don't ask again until the effect is
/// chosen again.
static REFUSED: AtomicBool = AtomicBool::new(false);

/// Screen glow was just switched on.
pub fn begin() {
    REFUSED.store(false, Ordering::Relaxed);
}

pub struct Capturer {
    pub small_w: u32,
    pub small_h: u32,
    from: Source,
}

enum Source {
    X(XGrab),
    Portal(Stream),
}

impl Capturer {
    pub fn new() -> Result<Self, String> {
        if desktop() == Desktop::X11 {
            let g = XGrab::new().ok_or("the X server can't shrink the screen (XRender missing)")?;
            let (w, h) = *g.sizes.last().unwrap();
            return Ok(Capturer { small_w: w as u32, small_h: h as u32, from: Source::X(g) });
        }
        if REFUSED.load(Ordering::Relaxed) {
            return Err("screen sharing wasn't allowed; choose Screen glow again to be asked again".into());
        }
        let s = Stream::from_portal().inspect_err(|_| REFUSED.store(true, Ordering::Relaxed))?;
        Ok(Capturer { small_w: SW as u32, small_h: SH as u32, from: Source::Portal(s) })
    }

    /// For the log: how the picture is made.
    pub fn how(&self) -> String {
        match &self.from {
            Source::X(g) => format!(", X11 in {} steps", g.sizes.len()),
            Source::Portal(_) => ", desktop portal and PipeWire".into(),
        }
    }

    /// Ok(Some(pixels)) new frame (RGB f32), Ok(None) unchanged, Err -> recreate.
    pub fn grab(&mut self, timeout_ms: u32) -> Result<Option<Pixels>, String> {
        match &mut self.from {
            Source::X(g) => g.grab(timeout_ms),
            Source::Portal(s) => s.next(timeout_ms),
        }
    }
}

/// Dev check (--probe): the average colour of the screen's left and right half.
pub fn probe() -> String {
    let mut c = match Capturer::new() {
        Ok(c) => c,
        Err(e) => return format!("screen: {e}"),
    };
    for _ in 0..100 {
        match c.grab(50) {
            Ok(Some(px)) => {
                let w = c.small_w as usize;
                let half = |right: bool| {
                    let v: Vec<&[f32; 3]> = px.iter().enumerate().filter(|(i, _)| (i % w >= w / 2) == right).map(|(_, p)| p).collect();
                    let a: [f32; 3] = std::array::from_fn(|k| v.iter().map(|p| p[k]).sum::<f32>() / v.len() as f32 * 255.0);
                    format!("{:.0},{:.0},{:.0}", a[0], a[1], a[2])
                };
                return format!("screen: {}x{}{}, left {}, right {}", c.small_w, c.small_h, c.how(), half(false), half(true));
            }
            Ok(None) => {}
            Err(e) => return format!("screen: {e}"),
        }
    }
    "screen: no picture".into()
}

// ---------------------------------------------------------------------- X11
struct XGrab {
    x: x11::X,
    /// the screen, then each smaller step
    pics: Vec<render::Picture>,
    maps: Vec<u32>,
    sizes: Vec<(u16, u16)>,
    origin: (i32, i32),
    damage: damage::Damage,
    last: Instant,
    changed: bool,
}

impl XGrab {
    fn new() -> Option<Self> {
        let x = x11::connect()?;
        let c = &x.conn;
        render::query_version(c, 0, 11).ok()?.reply().ok()?;
        damage::query_version(c, 1, 1).ok()?.reply().ok()?;
        xfixes::query_version(c, 5, 0).ok()?.reply().ok()?;
        let screen = c.setup().roots.iter().find(|s| s.root == x.root)?;
        let depth = screen.root_depth;
        let formats = render::query_pict_formats(c).ok()?.reply().ok()?;
        let format = formats.screens.iter().flat_map(|s| &s.depths).flat_map(|d| &d.visuals).find(|v| v.visual == screen.root_visual)?.format;
        let mon = x.monitors().into_iter().next()?;
        // the screen as shown, with everything on it
        let pic = c.generate_id().ok()?;
        render::create_picture(c, pic, x.root, format, &render::CreatePictureAux::new().subwindowmode(SubwindowMode::INCLUDE_INFERIORS)).ok()?;
        let (mut pics, mut maps, mut sizes) = (vec![pic], Vec::new(), Vec::new());
        let (mut w, mut h) = (mon[2] as u16, mon[3] as u16);
        while w > 128 || sizes.is_empty() {
            (w, h) = ((w / 2).max(1), (h / 2).max(1));
            let (map, pic) = (c.generate_id().ok()?, c.generate_id().ok()?);
            c.create_pixmap(depth, map, x.root, w, h).ok()?;
            render::create_picture(c, pic, map, format, &render::CreatePictureAux::new()).ok()?;
            maps.push(map);
            pics.push(pic);
            sizes.push((w, h));
        }
        // each step reads the one before at double scale; "bilinear" then averages 2x2 pixels
        let (one, two) = (1 << 16, 2 << 16);
        let t = render::Transform { matrix11: two, matrix12: 0, matrix13: 0, matrix21: 0, matrix22: two, matrix23: 0, matrix31: 0, matrix32: 0, matrix33: one };
        for p in &pics[..pics.len() - 1] {
            render::set_picture_transform(c, *p, t).ok()?;
            render::set_picture_filter(c, *p, b"bilinear", &[]).ok()?;
        }
        let d = c.generate_id().ok()?;
        damage::create(c, d, x.root, damage::ReportLevel::NON_EMPTY).ok()?.check().ok()?;
        Some(XGrab { pics, maps, sizes, origin: (mon[0], mon[1]), damage: d, last: Instant::now(), changed: true, x })
    }

    fn grab(&mut self, timeout_ms: u32) -> Result<Option<Pixels>, String> {
        let c = &self.x.conn;
        let err = |e: &dyn std::fmt::Display| format!("X11: {e}");
        while let Some(ev) = c.poll_for_event().map_err(|e| err(&e))? {
            use x11rb::protocol::Event;
            match ev {
                Event::DamageNotify(_) => self.changed = true,
                Event::Error(e) => return Err(format!("X11: {e:?}")),
                _ => {}
            }
        }
        // full-screen games may draw past the change report: look twice a second regardless
        if !self.changed && self.last.elapsed() < Duration::from_millis(500) {
            // nothing wakes this when the picture changes, so never long
            std::thread::sleep(Duration::from_millis(timeout_ms.min(33) as u64));
            return Ok(None);
        }
        self.changed = false;
        self.last = Instant::now();
        damage::subtract(c, self.damage, x11rb::NONE, x11rb::NONE).map_err(|e| err(&e))?;
        for (i, (w, h)) in self.sizes.iter().enumerate() {
            let (sx, sy) = if i == 0 { (self.origin.0 / 2, self.origin.1 / 2) } else { (0, 0) };
            render::composite(c, render::PictOp::SRC, self.pics[i], x11rb::NONE, self.pics[i + 1], sx as i16, sy as i16, 0, 0, 0, 0, *w, *h).map_err(|e| err(&e))?;
        }
        let (w, h) = *self.sizes.last().unwrap();
        let img = c.get_image(ImageFormat::Z_PIXMAP, *self.maps.last().unwrap(), 0, 0, w, h, !0).map_err(|e| err(&e))?.reply().map_err(|e| err(&e))?;
        let n = w as usize * h as usize;
        // 24-bit colour in 4 bytes, blue first (on every PC)
        if img.data.len() < n * 4 {
            return Err(format!("X11: unexpected picture format (depth {})", img.depth));
        }
        Ok(Some(img.data[..n * 4].chunks_exact(4).map(|p| [p[2] as f32 / 255.0, p[1] as f32 / 255.0, p[0] as f32 / 255.0]).collect()))
    }
}

// ---------------------------------------------------------------------- Wayland
const SW: usize = 120;
const SH: usize = 68;

/// GStreamer, writing shrunk pictures to a pipe.
struct Stream {
    child: Child,
    shared: Arc<(Mutex<Latest>, Condvar)>,
    /// the sharing session lives as long as this connection
    _bus: Option<zbus::blocking::Connection>,
}

#[derive(Default)]
struct Latest {
    frame: Option<Pixels>,
    ended: bool,
}

impl Drop for Stream {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Stream {
    fn next(&mut self, timeout_ms: u32) -> Result<Option<Pixels>, String> {
        let (m, cv) = &*self.shared;
        let g = m.lock().unwrap();
        let (mut g, _) = cv.wait_timeout_while(g, Duration::from_millis(timeout_ms as u64), |l| l.frame.is_none() && !l.ended).unwrap();
        if g.ended {
            return Err("the screen stream ended".into());
        }
        Ok(g.frame.take())
    }

    /// Runs `source` (GStreamer elements) through the shrinking pipeline.
    fn run(source: &[String], pass: Option<OwnedFd>, bus: Option<zbus::blocking::Connection>) -> Result<Stream, String> {
        let mut cmd = Command::new("gst-launch-1.0");
        cmd.arg("-q").args(source);
        cmd.args(["!", "videorate", "drop-only=true", "max-rate=30", "!", "videoconvert", "!", "videoscale", "add-borders=false", "!"]);
        cmd.arg(format!("video/x-raw,format=RGBx,width={SW},height={SH},pixel-aspect-ratio=1/1"));
        cmd.args(["!", "fdsink", "fd=1", "sync=false"]);
        cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
        let fd = pass.as_ref().map(|f| f.as_raw_fd());
        unsafe {
            cmd.pre_exec(move || {
                if let Some(fd) = fd {
                    libc::fcntl(fd, libc::F_SETFD, 0); // GStreamer gets the PipeWire connection
                }
                libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGTERM);
                Ok(())
            });
        }
        let mut child = cmd.spawn().map_err(|e| format!("gst-launch-1.0: {e} (install GStreamer's tools and its PipeWire plugin)"))?;
        let mut out = child.stdout.take().unwrap();
        let shared: Arc<(Mutex<Latest>, Condvar)> = Default::default();
        let to = shared.clone();
        let _ = std::thread::Builder::new().name("glow-frames".into()).spawn(move || {
            let mut b = vec![0u8; SW * SH * 4];
            while out.read_exact(&mut b).is_ok() {
                let px = b.chunks_exact(4).map(|p| [p[0] as f32 / 255.0, p[1] as f32 / 255.0, p[2] as f32 / 255.0]).collect();
                to.0.lock().unwrap().frame = Some(px);
                to.1.notify_one();
            }
            to.0.lock().unwrap().ended = true;
            to.1.notify_one();
        });
        Ok(Stream { child, shared, _bus: bus })
    }

    /// Asks the desktop to share the screen (org.freedesktop.portal.ScreenCast).
    fn from_portal() -> Result<Stream, String> {
        let bus = zbus::blocking::Connection::session().map_err(|e| e.to_string())?;
        let token_file = crate::settings::dir().join("screen-share-token");
        let session_token = "pulse_acer_glow";
        let r = request(&bus, "CreateSession", None, None, HashMap::from([("session_handle_token", Value::from(session_token))]), 20)?;
        let session: String = r.get("session_handle").and_then(|v| v.downcast_ref::<String>().ok()).ok_or("no session")?;
        let session = OwnedObjectPath::try_from(session).map_err(|e| e.to_string())?;
        // one screen; remember the answer until it's taken back
        let mut opts = HashMap::from([("types", Value::from(1u32)), ("multiple", Value::from(false)), ("persist_mode", Value::from(2u32))]);
        if let Ok(t) = std::fs::read_to_string(&token_file) {
            opts.insert("restore_token", Value::from(t.trim().to_string()));
        }
        request(&bus, "SelectSources", Some(&session), None, opts, 20)?;
        // here the desktop shows its question, unless it remembers the answer
        let r = request(&bus, "Start", Some(&session), Some(""), HashMap::new(), 180)?;
        if let Some(t) = r.get("restore_token").and_then(|v| v.downcast_ref::<String>().ok()) {
            let _ = std::fs::write(&token_file, t);
        }
        let streams: Vec<(u32, HashMap<String, OwnedValue>)> =
            r.get("streams").and_then(|v| v.try_clone().ok()).and_then(|v| v.try_into().ok()).ok_or("no screen chosen")?;
        let node = streams.first().ok_or("no screen chosen")?.0;
        let none: HashMap<&str, Value> = HashMap::new();
        let m = bus.call_method(Some(PORTAL), PATH, Some(CAST), "OpenPipeWireRemote", &(&session, none)).map_err(|e| e.to_string())?;
        let fd: zbus::zvariant::OwnedFd = m.body().deserialize().map_err(|e| e.to_string())?;
        let fd: OwnedFd = fd.into();
        let source = vec!["pipewiresrc".into(), format!("fd={}", fd.as_raw_fd()), format!("path={node}"), "do-timestamp=true".into()];
        Stream::run(&source, Some(fd), Some(bus))
    }
}

const PORTAL: &str = "org.freedesktop.portal.Desktop";
const PATH: &str = "/org/freedesktop/portal/desktop";
const CAST: &str = "org.freedesktop.portal.ScreenCast";

/// One portal request: the call returns at once, the answer arrives as a signal.
fn request(
    bus: &zbus::blocking::Connection,
    method: &str,
    session: Option<&OwnedObjectPath>,
    parent: Option<&str>,
    mut options: HashMap<&str, Value<'_>>,
    secs: u64,
) -> Result<HashMap<String, OwnedValue>, String> {
    static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let e = |e: zbus::Error| format!("{method}: {e}");
    let token = format!("pulse_acer_{}_{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed));
    options.insert("handle_token", Value::from(token.clone()));
    // the answer's address is known beforehand, so it can't be missed
    let me = bus.unique_name().ok_or("no bus name")?.trim_start_matches(':').replace('.', "_");
    let handle = ObjectPath::try_from(format!("/org/freedesktop/portal/desktop/request/{me}/{token}")).map_err(|e| e.to_string())?;
    let rule = zbus::MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .interface("org.freedesktop.portal.Request")
        .and_then(|b| b.member("Response"))
        .and_then(|b| b.path(handle))
        .map_err(e)?
        .build();
    let answers = zbus::blocking::MessageIterator::for_match_rule(rule, bus, Some(4)).map_err(e)?;
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        if let Some(Ok(m)) = answers.into_iter().next() {
            let _ = tx.send(m);
        }
    });
    match (session, parent) {
        (None, _) => bus.call_method(Some(PORTAL), PATH, Some(CAST), method, &(options,)),
        (Some(s), None) => bus.call_method(Some(PORTAL), PATH, Some(CAST), method, &(s, options)),
        (Some(s), Some(p)) => bus.call_method(Some(PORTAL), PATH, Some(CAST), method, &(s, p, options)),
    }
    .map_err(e)?;
    let m = rx.recv_timeout(Duration::from_secs(secs)).map_err(|_| format!("{method}: no answer"))?;
    let (code, results): (u32, HashMap<String, OwnedValue>) = m.body().deserialize().map_err(e)?;
    if code != 0 {
        return Err(format!("{method}: not allowed ({code})"));
    }
    Ok(results)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// GStreamer's own test picture through the same pipeline (needs gst-launch-1.0;
    /// PULSE_TEST_GST=1, as in GitHub Actions).
    #[test]
    fn shrunk_frames_arrive() {
        if std::env::var_os("PULSE_TEST_GST").is_none() {
            return;
        }
        let src: Vec<String> = ["videotestsrc", "pattern=red", "!", "video/x-raw,width=1920,height=1080,framerate=30/1"].iter().map(|s| s.to_string()).collect();
        let mut s = Stream::run(&src, None, None).unwrap();
        let f = (0..100).find_map(|_| s.next(100).unwrap()).expect("a frame");
        assert_eq!(f.len(), SW * SH);
        assert!(f.iter().all(|p| p[0] > 0.9 && p[1] < 0.1 && p[2] < 0.1), "{:?}", f[0]);
    }
}
