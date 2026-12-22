//! X11 side of desktop.rs, also used on Wayland for the windows XWayland shows: the window in
//! front, the window list, and placing Pulse's own overlay and quick panel (Pulse's windows
//! are X11 windows wherever an X server is there, see main.rs).

use super::Win;
use std::collections::HashMap;
use std::sync::Mutex;
use x11rb::connection::Connection;
use x11rb::protocol::xproto::*;
use x11rb::protocol::{randr, res, shape, xfixes};
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;

pub struct X {
    pub conn: RustConnection,
    pub root: Window,
    atoms: HashMap<&'static str, Atom>,
}

const ATOMS: [&str; 13] = [
    "_NET_ACTIVE_WINDOW", "_NET_CLIENT_LIST", "_NET_CLIENT_LIST_STACKING", "_NET_WM_PID", "_NET_CLOSE_WINDOW", "_NET_WORKAREA",
    "_NET_WM_WINDOW_OPACITY", "_NET_WM_STATE", "_NET_WM_STATE_SKIP_TASKBAR", "_NET_WM_STATE_SKIP_PAGER", "_NET_WM_WINDOW_TYPE", "_NET_WM_WINDOW_TYPE_DESKTOP",
    "_NET_WM_STATE_FULLSCREEN",
];

impl X {
    fn open() -> Option<X> {
        let (conn, screen) = x11rb::connect(None).ok()?;
        let root = conn.setup().roots.get(screen)?.root;
        let mut atoms = HashMap::new();
        for a in ATOMS {
            atoms.insert(a, conn.intern_atom(false, a.as_bytes()).ok()?.reply().ok()?.atom);
        }
        let _ = xfixes::query_version(&conn, 5, 0).ok()?.reply();
        let _ = res::query_version(&conn, 1, 2).ok().and_then(|c| c.reply().ok());
        Some(X { conn, root, atoms })
    }

    fn atom(&self, a: &'static str) -> Atom {
        self.atoms[a]
    }

    fn numbers(&self, w: Window, prop: &'static str) -> Vec<u32> {
        self.conn
            .get_property(false, w, self.atom(prop), AtomEnum::ANY, 0, 4096)
            .ok()
            .and_then(|c| c.reply().ok())
            .and_then(|r| r.value32().map(|v| v.collect()))
            .unwrap_or_default()
    }

    /// The window's process. The X server knows it for certain; a program in a sandbox
    /// (Flatpak) only knows its number inside the sandbox.
    fn pid(&self, w: Window) -> u32 {
        let spec = res::ClientIdSpec { client: w, mask: res::ClientIdMask::LOCAL_CLIENT_PID };
        let real = res::query_client_ids(&self.conn, &[spec]).ok().and_then(|c| c.reply().ok()).and_then(|r| r.ids.iter().find_map(|i| i.value.first().copied()));
        real.filter(|p| *p > 0).or_else(|| self.numbers(w, "_NET_WM_PID").first().copied()).unwrap_or(0)
    }

    fn win(&self, w: Window) -> Win {
        let class = self
            .conn
            .get_property(false, w, AtomEnum::WM_CLASS, AtomEnum::STRING, 0, 256)
            .ok()
            .and_then(|c| c.reply().ok())
            .and_then(|r| r.value.split(|b| *b == 0).nth(1).map(|c| String::from_utf8_lossy(c).to_lowercase()))
            .unwrap_or_default();
        Win { pid: self.pid(w), class, id: String::new(), x11: w }
    }

    fn active(&self) -> Option<Window> {
        self.numbers(self.root, "_NET_ACTIVE_WINDOW").first().copied().filter(|w| *w > 1)
    }

    /// Position on the screen and size.
    fn rect(&self, w: Window) -> Option<[i32; 4]> {
        let g = self.conn.get_geometry(w).ok()?.reply().ok()?;
        let p = self.conn.translate_coordinates(w, self.root, 0, 0).ok()?.reply().ok()?;
        Some([p.dst_x as i32, p.dst_y as i32, g.width as i32, g.height as i32])
    }

    fn message(&self, w: Window, kind: &'static str, data: [u32; 5]) {
        let ev = ClientMessageEvent::new(32, w, self.atom(kind), data);
        let _ = self.conn.send_event(false, self.root, EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY, ev);
        let _ = self.conn.flush();
    }

    /// The monitors as [x, y, width, height], the primary one first.
    pub fn monitors(&self) -> Vec<[i32; 4]> {
        let mut m: Vec<(bool, [i32; 4])> = randr::get_monitors(&self.conn, self.root, true)
            .ok()
            .and_then(|c| c.reply().ok())
            .map(|r| r.monitors.iter().map(|m| (m.primary, [m.x as i32, m.y as i32, m.width as i32, m.height as i32])).collect())
            .unwrap_or_default();
        m.sort_by_key(|(p, _)| !p);
        if m.is_empty() {
            if let Some(r) = self.rect(self.root) {
                m.push((true, r));
            }
        }
        m.into_iter().map(|(_, r)| r).collect()
    }

    fn monitor_at(&self, x: i32, y: i32) -> Option<[i32; 4]> {
        let all = self.monitors();
        all.iter().find(|m| x >= m[0] && x < m[0] + m[2] && y >= m[1] && y < m[1] + m[3]).or(all.first()).copied()
    }
}

static SHARED: Mutex<Option<X>> = Mutex::new(None);

/// Runs `f` on Pulse's own X connection, opened when first needed and again if it broke.
fn with<R>(f: impl FnOnce(&X) -> Option<R>) -> Option<R> {
    let mut g = SHARED.lock().unwrap();
    if g.is_none() {
        if std::env::var_os("DISPLAY").is_none_or(|d| d.is_empty()) {
            return None;
        }
        *g = X::open();
    }
    let x = g.as_ref()?;
    // events nobody asked for must not pile up
    let alive = loop {
        match x.conn.poll_for_event() {
            Ok(Some(_)) => {}
            Ok(None) => break true,
            Err(_) => break false,
        }
    };
    if !alive {
        *g = None;
        return None;
    }
    f(x)
}

/// A connection of the caller's own (screen capture, frame rate).
pub fn connect() -> Option<X> {
    X::open()
}

/// Pulse's windows can be placed and made click-through: an X server is there.
pub fn there() -> bool {
    with(|_| Some(())).is_some()
}

pub fn active() -> Option<Win> {
    with(|x| x.active().map(|w| x.win(w)))
}

pub fn windows() -> Vec<Win> {
    with(|x| {
        let desktop = x.atom("_NET_WM_WINDOW_TYPE_DESKTOP");
        Some(x.numbers(x.root, "_NET_CLIENT_LIST").into_iter().filter(|w| !x.numbers(*w, "_NET_WM_WINDOW_TYPE").contains(&desktop)).map(|w| x.win(w)).collect())
    })
    .unwrap_or_default()
}

pub fn close(w: u32) {
    with(|x| {
        x.message(w, "_NET_CLOSE_WINDOW", [0, 2, 0, 0, 0]);
        Some(())
    });
}

pub fn cursor() -> Option<(i32, i32)> {
    with(|x| {
        let p = x.conn.query_pointer(x.root).ok()?.reply().ok()?;
        Some((p.root_x as i32, p.root_y as i32))
    })
}

/// Brings a window to the front with the focus, as a taskbar would.
pub fn activate(w: u32) {
    with(|x| {
        x.message(w, "_NET_ACTIVE_WINDOW", [2, 0, 0, 0, 0]);
        Some(())
    });
}

/// No other app's window lies over `w`: None when the desktop doesn't say.
pub fn covered(w: u32) -> Option<bool> {
    with(|x| {
        let stack = x.numbers(x.root, "_NET_CLIENT_LIST_STACKING"); // bottom first
        let at = stack.iter().position(|s| *s == w)?;
        let me = x.rect(w)?;
        Some(stack[at + 1..].iter().any(|o| {
            let shown = x.conn.get_window_attributes(*o).ok().and_then(|c| c.reply().ok()).is_some_and(|a| a.map_state == MapState::VIEWABLE);
            shown && x.rect(*o).is_some_and(|r| r[0] < me[0] + me[2] && me[0] < r[0] + r[2] && r[1] < me[1] + me[3] && me[1] < r[1] + r[3])
        }))
    })
}

/// The desktop itself has the focus (or nothing has).
pub fn nothing_in_front() -> bool {
    with(|x| {
        let Some(w) = x.active() else { return Some(true) };
        Some(x.numbers(w, "_NET_WM_WINDOW_TYPE").contains(&x.atom("_NET_WM_WINDOW_TYPE_DESKTOP")) || x.pid(w) == std::process::id())
    })
    .unwrap_or(false)
}

/// The in-game overlay: clicks go through it, `alpha` (0-255) see-through, in a corner (0 top
/// right, 1 top left, 2 bottom right, 3 bottom left, 4 bottom centre) of the screen the app in front is on, above
/// everything.
pub fn style_overlay(w: u32, size: (u32, u32), margin: i32, corner: u8, alpha: u8) {
    with(|x| {
        // an empty input shape: the mouse never sees the window
        let none = x.conn.generate_id().ok()?;
        xfixes::create_region(&x.conn, none, &[]).ok()?;
        xfixes::set_window_shape_region(&x.conn, w, shape::SK::INPUT, 0, 0, none).ok()?;
        xfixes::destroy_region(&x.conn, none).ok()?;
        let opacity = (alpha as u64 * u32::MAX as u64 / 255) as u32;
        x.conn.change_property32(PropMode::REPLACE, w, x.atom("_NET_WM_WINDOW_OPACITY"), AtomEnum::CARDINAL, &[opacity]).ok()?;
        let front = x.active().filter(|a| *a != w).and_then(|a| x.rect(a)).map(|r| (r[0] + r[2] / 2, r[1] + r[3] / 2)).unwrap_or((i32::MIN, 0));
        let m = x.monitor_at(front.0, front.1)?;
        let px = if corner == 4 { m[0] + (m[2] - size.0 as i32) / 2 } else if corner % 2 == 1 { m[0] + margin } else { m[0] + m[2] - size.0 as i32 - margin };
        let py = if corner == 4 { m[1] + m[3] - size.1 as i32 - margin * 6 } else if corner >= 2 { m[1] + m[3] - size.1 as i32 - margin } else { m[1] + margin };
        x.conn.configure_window(w, &ConfigureWindowAux::new().x(px).y(py).stack_mode(StackMode::ABOVE)).ok()?;
        x.conn.flush().ok()
    });
}

/// The quick panel: next to the panel with the tray icon (top right on desktops with a top
/// bar, else bottom right) of the screen the mouse is on, in front, not in the taskbar.
pub fn place_quick(w: u32, size: (u32, u32), margin: i32) {
    with(|x| {
        let p = x.conn.query_pointer(x.root).ok()?.reply().ok()?;
        let m = x.monitor_at(p.root_x as i32, p.root_y as i32)?;
        // free area without panels, for the whole desktop; cut to this screen
        let wa = x.numbers(x.root, "_NET_WORKAREA");
        let wa: Vec<i32> = if wa.len() >= 4 { wa[..4].iter().map(|v| *v as i32).collect() } else { m.to_vec() };
        let (left, top) = (m[0].max(wa[0]), m[1].max(wa[1]));
        let (right, bottom) = ((m[0] + m[2]).min(wa[0] + wa[2]), (m[1] + m[3]).min(wa[1] + wa[3]));
        let top_bar = top > m[1] && bottom >= m[1] + m[3];
        let px = (right - size.0 as i32 - margin).max(left);
        let py = if top_bar { top + margin } else { (bottom - size.1 as i32 - margin).max(top) };
        x.conn.configure_window(w, &ConfigureWindowAux::new().x(px).y(py).stack_mode(StackMode::ABOVE)).ok()?;
        for s in ["_NET_WM_STATE_SKIP_TASKBAR", "_NET_WM_STATE_SKIP_PAGER"] {
            x.message(w, "_NET_WM_STATE", [1, x.atom(s), 0, 2, 0]);
        }
        x.message(w, "_NET_ACTIVE_WINDOW", [2, 0, 0, 0, 0]);
        Some(())
    });
}

/// The app in front fills its screen (native Wayland windows don't show up here).
pub fn full_screen() -> bool {
    with(|x| {
        let w = x.active()?;
        Some(x.pid(w) != std::process::id() && x.numbers(w, "_NET_WM_STATE").contains(&x.atom("_NET_WM_STATE_FULLSCREEN")))
    })
    .unwrap_or(false)
}

/// Where the mouse pointer is. A Wayland desktop only tells X11 while the pointer is over an X11
/// window, so there it counts only inside the window in front.
pub fn pointer() -> Option<(i32, i32)> {
    with(|x| {
        let p = x.conn.query_pointer(x.root).ok()?.reply().ok()?;
        let at = (p.root_x as i32, p.root_y as i32);
        if std::env::var_os("WAYLAND_DISPLAY").is_some_and(|d| !d.is_empty()) {
            let r = x.rect(x.active()?)?;
            if at.0 < r[0] || at.0 >= r[0] + r[2] || at.1 < r[1] || at.1 >= r[1] + r[3] {
                return None;
            }
        }
        Some(at)
    })
}

/// The quick wheel: in the middle of the screen the app in front is on, with the focus.
pub fn place_wheel(w: u32, size: (u32, u32), spot: Option<(i32, i32)>, around: impl Fn((i32, i32), (i32, i32), [i32; 4]) -> (i32, i32)) {
    with(|x| {
        let front = x.active().filter(|a| *a != w).and_then(|a| x.rect(a)).map(|r| (r[0] + r[2] / 2, r[1] + r[3] / 2));
        let m = match front.or_else(|| x.rect(w).map(|r| (r[0] + r[2] / 2, r[1] + r[3] / 2))) {
            Some((px, py)) => x.monitor_at(px, py)?,
            None => x.monitor_at(i32::MIN, 0)?,
        };
        let at = match spot {
            Some(s) => {
                let m = x.monitor_at(s.0, s.1)?;
                around(s, (size.0 as i32, size.1 as i32), [m[0], m[1], m[0] + m[2], m[1] + m[3]])
            }
            None => (m[0] + (m[2] - size.0 as i32) / 2, m[1] + (m[3] - size.1 as i32) / 2),
        };
        x.conn.configure_window(w, &ConfigureWindowAux::new().x(at.0).y(at.1).stack_mode(StackMode::ABOVE)).ok()?;
        for s in ["_NET_WM_STATE_SKIP_TASKBAR", "_NET_WM_STATE_SKIP_PAGER"] {
            x.message(w, "_NET_WM_STATE", [1, x.atom(s), 0, 2, 0]);
        }
        x.message(w, "_NET_ACTIVE_WINDOW", [2, 0, 0, 0, 0]);
        x.conn.flush().ok()
    });
}

/// Milliseconds since the last input, from the X server. Only right on a real X11 session:
/// XWayland sees just the input that goes to its own windows.
pub fn idle_ms() -> Option<u32> {
    with(|x| x11rb::protocol::screensaver::query_info(&x.conn, x.root).ok()?.reply().ok().map(|r| r.ms_since_user_input))
}

/// Turns the screen off until the next key press or mouse movement.
pub fn screen_off() -> bool {
    use x11rb::protocol::dpms;
    with(|x| {
        if !dpms::capable(&x.conn).ok()?.reply().ok()?.capable {
            return None;
        }
        dpms::enable(&x.conn).ok()?;
        dpms::force_level(&x.conn, dpms::DPMSMode::OFF).ok()?.check().ok()
    })
    .is_some()
}

/// On a real X server with a window manager (GitHub Actions: Xvfb and openbox).
#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;
    use x11rb::protocol::present;

    /// Red left half, blue right half, filling `size` at 0,0.
    fn window(x: &X, size: (u16, u16), managed: bool) -> (u32, u32) {
        let c = &x.conn;
        let screen = &c.setup().roots[0];
        let (w, pix, gc) = (c.generate_id().unwrap(), c.generate_id().unwrap(), c.generate_id().unwrap());
        let aux = CreateWindowAux::new().override_redirect(if managed { 0 } else { 1 });
        c.create_window(0, w, x.root, 0, 0, size.0, size.1, 0, WindowClass::INPUT_OUTPUT, 0, &aux).unwrap();
        c.change_property8(PropMode::REPLACE, w, AtomEnum::WM_CLASS, AtomEnum::STRING, b"testgame\0TestGame\0").unwrap();
        c.create_pixmap(screen.root_depth, pix, w, size.0, size.1).unwrap();
        c.create_gc(gc, pix, &CreateGCAux::new().foreground(0xFF0000)).unwrap();
        c.poly_fill_rectangle(pix, gc, &[Rectangle { x: 0, y: 0, width: size.0 / 2, height: size.1 }]).unwrap();
        c.change_gc(gc, &ChangeGCAux::new().foreground(0x0000FF)).unwrap();
        c.poly_fill_rectangle(pix, gc, &[Rectangle { x: size.0 as i16 / 2, y: 0, width: size.0 / 2, height: size.1 }]).unwrap();
        c.map_window(w).unwrap();
        c.flush().unwrap();
        std::thread::sleep(Duration::from_millis(500));
        c.copy_area(pix, w, gc, 0, 0, 0, 0, size.0, size.1).unwrap();
        c.flush().unwrap();
        std::thread::sleep(Duration::from_millis(200));
        (w, pix)
    }

    #[test]
    fn on_a_real_x_server() {
        if std::env::var_os("PULSE_TEST_X").is_none() {
            return;
        }
        let x = connect().unwrap();
        let mon = x.monitors()[0];

        // Screen glow: what is on the screen, left and right
        let (cover, _) = window(&x, (mon[2] as u16, mon[3] as u16), false);
        let seen = crate::glow::probe();
        assert!(seen.contains("left 255,0,0") && seen.contains("right 0,0,255"), "{seen}");
        x.conn.destroy_window(cover).unwrap();

        // the app in front, its process and class
        let (game, pix) = window(&x, (640, 360), true);
        activate(game);
        std::thread::sleep(Duration::from_millis(500));
        let front = active().expect("a window in front");
        assert_eq!((front.x11, front.pid, front.class.as_str()), (game, std::process::id(), "testgame"));
        assert!(windows().iter().any(|w| w.x11 == game));
        assert_eq!(covered(game), Some(false));

        // the overlay: in its corner, and the mouse goes through it
        let (over, _) = window(&x, (200, 80), false);
        style_overlay(over, (200, 80), 18, 0, 200);
        assert_eq!(x.rect(over), Some([mon[0] + mon[2] - 218, mon[1] + 18, 200, 80]));
        let shape = shape::get_rectangles(&x.conn, over, shape::SK::INPUT).unwrap().reply().unwrap();
        assert!(shape.rectangles.is_empty());
        assert_eq!(active().map(|w| w.x11), Some(game), "the overlay must not take the focus");

        // frame rate: 60 frames a second presented to the game's window
        crate::fps::start();
        std::thread::sleep(Duration::from_millis(1500));
        crate::fps::take(std::process::id());
        for serial in 0..120 {
            present::pixmap(&x.conn, game, pix, serial, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, &[]).unwrap();
            x.conn.flush().unwrap();
            std::thread::sleep(Duration::from_micros(16_000));
        }
        let s = crate::fps::take(std::process::id()).expect("frames");
        assert!((40.0..75.0).contains(&s.fps), "{}", s.fps);
        crate::fps::stop();

        // closing asks the window, as its close button would
        let protocols = x.conn.intern_atom(false, b"WM_PROTOCOLS").unwrap().reply().unwrap().atom;
        let delete = x.conn.intern_atom(false, b"WM_DELETE_WINDOW").unwrap().reply().unwrap().atom;
        x.conn.change_property32(PropMode::REPLACE, game, protocols, AtomEnum::ATOM, &[delete]).unwrap();
        x.conn.flush().unwrap();
        std::thread::sleep(Duration::from_millis(200));
        close(game);
        std::thread::sleep(Duration::from_millis(500));
        let mut asked = false;
        while let Some(e) = x.conn.poll_for_event().unwrap() {
            asked |= matches!(e, x11rb::protocol::Event::ClientMessage(m) if m.window == game && m.data.as_data32()[0] == delete);
        }
        assert!(asked, "no close request arrived");
    }
}
