//! Notices when something wants your attention, for the keyboard notification flash:
//! - a taskbar button starts flashing (Discord, Teams, WhatsApp and most chat apps do this
//!   for a new message), via a shell hook;
//! - a Windows notification pops up, by watching for its pop-up window.
//! Only the fact that one appeared is used: no text, sender or app content is read.

use std::sync::OnceLock;
use std::sync::mpsc::Sender;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::w;

static TX: OnceLock<Sender<()>> = OnceLock::new();
static SHELL_MSG: OnceLock<u32> = OnceLock::new();
const HSHELL_FLASH: usize = 0x8006;
const TOAST_TIMER: usize = 1;

struct State {
    last_sent: Instant,
    toast_was_up: bool,
    /// windows whose taskbar button already got a flash: a button keeps flashing (and
    /// reporting) until its window is opened, which must not flash the keyboard on repeat
    flashed: Vec<isize>,
}

static mut STATE: Option<State> = None;

/// True for windows of any pulse.exe (this one, an older copy, the setup).
fn is_pulse(h: HWND) -> bool {
    use windows::Win32::System::Threading::{OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW};
    let mut pid = 0u32;
    unsafe { GetWindowThreadProcessId(h, Some(&mut pid)) };
    if pid == std::process::id() {
        return true;
    }
    unsafe {
        let Ok(p) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return false };
        let mut buf = [0u16; 520];
        let mut n = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(p, PROCESS_NAME_WIN32, windows::core::PWSTR(buf.as_mut_ptr()), &mut n).is_ok();
        let _ = windows::Win32::Foundation::CloseHandle(p);
        ok && String::from_utf16_lossy(&buf[..n as usize]).to_ascii_lowercase().ends_with("\\pulse.exe")
    }
}

fn fire() {
    // one flash for a burst of events
    #[allow(static_mut_refs)]
    let st = unsafe { STATE.as_mut() }.unwrap();
    if st.last_sent.elapsed() < Duration::from_secs(4) {
        return;
    }
    st.last_sent = Instant::now();
    if let Some(tx) = TX.get() {
        let _ = tx.send(());
    }
}

/// The notification pop-up window always exists; while idle it is cloaked and has no
/// height. It is showing a notification when it is uncloaked and has a height.
fn toast_up() -> bool {
    use windows::Win32::Foundation::RECT;
    use windows::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute};
    unsafe {
        let Ok(h) = FindWindowW(w!("Windows.UI.Core.CoreWindow"), w!("New notification")) else { return false };
        if h.is_invalid() || !IsWindowVisible(h).as_bool() {
            return false;
        }
        let mut cloaked = 0u32;
        let _ = DwmGetWindowAttribute(h, DWMWA_CLOAKED, &mut cloaked as *mut _ as *mut _, 4);
        let mut r = RECT::default();
        let _ = GetWindowRect(h, &mut r);
        cloaked == 0 && r.bottom - r.top > 20
    }
}

unsafe extern "system" fn wndproc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if Some(&msg) == SHELL_MSG.get() {
        // Only a real flash (0x8006). Plain HSHELL_REDRAW (6) arrives whenever a window's
        // title changes, e.g. switching browser tabs or opening an app: never flash for that.
        // A flash from the window already in front is not news either.
        // Nor is Pulse's own button, or its setup's (both are pulse.exe).
        let h = HWND(lp.0 as *mut _);
        if wp.0 == HSHELL_FLASH && unsafe { GetForegroundWindow() } != h && !is_pulse(h) {
            #[allow(static_mut_refs)]
            let st = unsafe { STATE.as_mut() }.unwrap();
            if st.flashed.contains(&lp.0) {
                return LRESULT(0);
            }
            st.flashed.push(lp.0);
            fire();
        }
        return LRESULT(0);
    }
    if msg == WM_TIMER && wp.0 == TOAST_TIMER {
        let up = toast_up();
        #[allow(static_mut_refs)]
        let st = unsafe { STATE.as_mut() }.unwrap();
        let rising = up && !st.toast_was_up;
        st.toast_was_up = up;
        // a window that has been opened, or is gone, may flash again
        let fg = unsafe { GetForegroundWindow() }.0 as isize;
        st.flashed.retain(|&w| w != fg && unsafe { IsWindow(Some(HWND(w as *mut _))) }.as_bool());
        if rising {
            fire();
        }
        return LRESULT(0);
    }
    unsafe { DefWindowProcW(h, msg, wp, lp) }
}

/// Starts the watcher thread. It sleeps in GetMessage: no CPU while nothing happens,
/// plus a window lookup every 700 ms for notification pop-ups.
pub fn start(tx: Sender<()>) {
    let _ = TX.set(tx);
    std::thread::Builder::new()
        .name("notify".into())
        .spawn(|| unsafe {
            STATE = Some(State { last_sent: Instant::now() - Duration::from_secs(60), toast_was_up: false, flashed: Vec::new() });
            let inst = GetModuleHandleW(None).unwrap_or_default();
            let wc = WNDCLASSW { lpfnWndProc: Some(wndproc), hInstance: inst.into(), lpszClassName: w!("PulseNotifyWatcher"), ..Default::default() };
            RegisterClassW(&wc);
            // a hidden top-level window: shell hooks are not delivered to message-only windows
            let Ok(h) = CreateWindowExW(WS_EX_TOOLWINDOW, w!("PulseNotifyWatcher"), w!(""), WS_POPUP, 0, 0, 0, 0, None, None, Some(inst.into()), None) else {
                crate::log("notification watcher: no window");
                return;
            };
            let _ = SHELL_MSG.set(RegisterWindowMessageW(w!("SHELLHOOK")));
            if !RegisterShellHookWindow(h).as_bool() {
                crate::log("notification watcher: shell hook refused");
            }
            SetTimer(Some(h), TOAST_TIMER, 700, None);
            let mut msg = MSG::default();
            while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        })
        .unwrap();
}
