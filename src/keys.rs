//! Low-level keyboard hook: NitroSense key -> open Pulse, Win/Menu key lock, key learning.
//! The hook only compares key codes; it never records or stores what is typed. For the
//! Typing lighting effect it counts presses per light zone (a quarter of the keyboard),
//! nothing more.
//! Windows: a low-level keyboard hook (below). Linux: evdev, through a small helper
//! service that keeps the typed keys to itself (keys/linux.rs).

#[cfg(windows)]
use std::sync::OnceLock;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU32};
#[cfg(windows)]
use std::sync::atomic::Ordering;
#[cfg(windows)]
use std::sync::mpsc::Sender;
#[cfg(windows)]
use windows::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
#[cfg(windows)]
use windows::Win32::UI::WindowsAndMessaging::*;

#[cfg_attr(not(windows), allow(dead_code))] // Release is for Windows
pub enum KeyEvent {
    /// when it was pressed
    Launch(std::time::Instant),
    Learned(u32, u32),
    /// An Acer firmware key event (see acpi.rs), raw event bytes.
    Hardware(Vec<u8>),
    /// Ctrl+Alt+O: show or hide the in-game overlay.
    Overlay,
    /// The NitroSense key went down: send the release it never sends (code, scan, extended).
    Release(u32, u32, bool),
    /// Ctrl+Alt+P next power mode, Ctrl+Alt+E next effect, Ctrl+Alt+K lights on / off
    Shortcut(Shortcut),
    /// Fn + keyboard light brighter (true) or dimmer
    Backlight(bool),
    /// The key taught as brighter (true) or dimmer, and its code
    LearnedLight(bool, u32),
    /// Ctrl+Alt+W: the quick wheel
    Wheel,
    /// A key for the wheel while it is open (wheel::Key)
    WheelKey(crate::wheel::Key),
    /// Caps (0), Num (1) or Scroll Lock (2) went on or off
    Lock(u8, bool),
}

#[derive(Clone, Copy, Debug)]
pub enum Shortcut {
    PowerMode,
    Effect,
    Lights,
}

pub static SHORTCUTS: AtomicBool = AtomicBool::new(true);
/// The quick wheel is open: the arrows, Enter, Esc and 1 to 8 are its own until it closes.
#[cfg(windows)]
static WHEEL: AtomicBool = AtomicBool::new(false);
/// Those of the wheel's keys that went down for the wheel: their release is kept from the game
/// too, even after it closed. One bit each, see `wheel_bit`.
#[cfg(windows)]
static WHEEL_DOWN: AtomicU32 = AtomicU32::new(0);

pub fn wheel_open(open: bool) {
    #[cfg(windows)]
    WHEEL.store(open, Relaxed);
    #[cfg(not(windows))]
    let _ = open; // its window has the focus and gets the keys itself
}

#[cfg(windows)]
fn wheel_bit(vk: u32) -> u32 {
    match vk {
        0x25..=0x28 => 1 << (vk - 0x25),
        0x0D => 1 << 4,
        0x1B => 1 << 5,
        _ => 1 << (6 + (vk - 0x31).min(8)),
    }
}

/// A key of the wheel's: true to keep it from the app in front.
#[cfg(windows)]
fn for_the_wheel(k: &KBDLLHOOKSTRUCT, down: bool) -> bool {
    use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_CONTROL};
    let Some(key) = crate::wheel::Key::from_vk(k.vkCode) else { return false };
    let bit = wheel_bit(k.vkCode);
    if !down {
        return WHEEL_DOWN.fetch_and(!bit, Relaxed) & bit != 0;
    }
    if WHEEL_DOWN.load(Relaxed) & bit != 0 {
        return true; // repeats while it is held
    }
    let held = |vk: u32| unsafe { GetAsyncKeyState(vk as i32) } as u16 & 0x8000 != 0;
    // a key held since before the wheel opened stays the game's, and so do Ctrl and Alt combinations
    if !WHEEL.load(Relaxed) || held(k.vkCode) || held(VK_CONTROL.0 as u32) || k.flags.0 & 0x20 != 0 {
        return false;
    }
    WHEEL_DOWN.fetch_or(bit, Relaxed);
    if let Some(tx) = TX.get() {
        let _ = tx.send(KeyEvent::WheelKey(key));
    }
    true
}

#[cfg(windows)]
static CAPS: AtomicBool = AtomicBool::new(false);
/// Caps, Num and Scroll Lock being held down
#[cfg(windows)]
static LOCK_HELD: [AtomicBool; 3] = [AtomicBool::new(false), AtomicBool::new(false), AtomicBool::new(false)];
/// Tell the window when Caps, Num or Scroll Lock changes, for the pop-up.
pub static LOCK_POPUP: AtomicBool = AtomicBool::new(false);

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
pub use linux::{available, caps_on, helper, idle_ms, ordinary_key, start};

/// Caps Lock is on (followed from its presses; read once when the hook starts).
#[cfg(windows)]
pub fn caps_on() -> bool {
    CAPS.load(Ordering::Relaxed)
}

/// Which of the keyboard's four light zones a key sits in, from where the key is on the
/// keyboard (its scan code). Used only to light that zone for the Typing effect: the key
/// itself is never kept, logged or sent anywhere.
fn zone_of(scan: u32, extended: bool) -> usize {
    // x: the key's position from the left edge, in key widths, on a laptop keyboard with a
    // number pad (about 19 keys wide)
    let x: f32 = match (scan, extended) {
        (0x01, _) => 0.0,                                     // Esc
        (0x3B..=0x44, false) => 1.0 + (scan - 0x3B) as f32 * 1.15, // F1-F10
        (0x57, false) => 12.5,                                // F11
        (0x58, false) => 13.6,                                // F12
        (0x29, _) => 0.0,                                     // `
        (0x02..=0x0D, _) => 1.0 + (scan - 0x02) as f32,       // 1 .. =
        (0x0E, _) => 13.5,                                    // Backspace
        (0x0F, _) => 0.4,                                     // Tab
        (0x10..=0x1B, _) => 1.5 + (scan - 0x10) as f32,       // Q .. ]
        (0x2B, _) => 13.6,                                    // backslash
        (0x3A, _) => 0.6,                                     // Caps Lock
        (0x1E..=0x28, _) => 1.8 + (scan - 0x1E) as f32,       // A .. '
        (0x1C, false) => 13.2,                                // Enter
        (0x2A | 0x56, _) => 0.8,                              // left Shift, ISO <>
        (0x2C..=0x35, false) => 2.3 + (scan - 0x2C) as f32,   // Z .. /
        (0x36, _) => 12.6,                                    // right Shift
        (0x1D, false) => 0.3,                                 // left Ctrl
        (0x5B, true) => 2.0,                                  // Win
        (0x38, false) => 3.0,                                 // left Alt
        (0x39, _) => 7.0,                                     // Space
        (0x38, true) => 10.0,                                 // right Alt
        (0x5D, true) => 11.0,                                 // Menu
        (0x1D, true) => 11.8,                                 // right Ctrl
        (0x47..=0x53, true) => 15.5,                          // arrows, Ins/Del/Home/End/PgUp/PgDn
        (0x45 | 0x37 | 0x47..=0x53, false) | (0x35 | 0x1C, true) => 17.5, // number pad
        _ => 7.0,
    };
    ((x / 19.0 * 4.0) as usize).min(3)
}

pub static LAUNCH_VK: AtomicU32 = AtomicU32::new(0);
#[cfg_attr(not(windows), allow(dead_code))]
pub static LAUNCH_SCAN: AtomicU32 = AtomicU32::new(0);
pub static LAUNCH_BLOCK: AtomicBool = AtomicBool::new(false);
pub static BLOCK_WIN: AtomicBool = AtomicBool::new(false);
pub static LEARNING: AtomicBool = AtomicBool::new(false);
/// What the key being learned is for: 0 opens Pulse, 1 keyboard light brighter, 2 dimmer
pub static LEARN_LIGHT: AtomicU8 = AtomicU8::new(0);
/// Keyboard light keys taught by hand, brighter and dimmer (0: none). Windows: `light_code`,
/// Linux: the key's evdev number.
static LIGHT_KEYS: [AtomicU32; 2] = [AtomicU32::new(0), AtomicU32::new(0)];

pub fn set_light_keys(codes: [u32; 2]) {
    for (k, c) in LIGHT_KEYS.iter().zip(codes) {
        k.store(c, Relaxed);
    }
}

/// How a taught key is remembered: its scan code (the light keys share key code 0xFF), or its
/// key code where it has no scan code.
#[cfg(any(windows, test))]
fn light_code(vk: u32, scan: u32, extended: bool) -> u32 {
    if scan & 0xFF != 0 { (scan & 0xFF) | (extended as u32) << 8 } else { vk | 1 << 16 }
}

/// Whether a code is one of the taught keys: brighter (true) or dimmer.
fn taught_light(code: u32) -> Option<bool> {
    (0..2).find(|i| code != 0 && LIGHT_KEYS[*i].load(Relaxed) == code).map(|i| i == 0)
}

/// The light keys' usual codes count on this laptop.
pub fn expect_light_keys(yes: bool) {
    #[cfg(windows)]
    BACKLIGHT_KEYS.store(yes, Relaxed);
    EXPECTED.store(yes, Relaxed);
}
static EXPECTED: AtomicBool = AtomicBool::new(false);

pub fn knows_light_keys() -> bool {
    EXPECTED.load(Relaxed)
}

/// Pulse gets to see special keys (always on Windows).
#[cfg(windows)]
pub fn available() -> bool {
    true
}
#[cfg(windows)]
static TX: OnceLock<Sender<KeyEvent>> = OnceLock::new();

#[cfg(windows)]
const LLKHF_INJECTED_FLAG: u32 = 0x10;

/// Keys every keyboard has (letters, digits, Win, Shift, arrows, F1-F12, punctuation...).
/// While learning the NitroSense key these pass straight through, so a stray press can't
/// turn an everyday key into the Pulse key.
#[cfg(windows)]
pub fn ordinary_key(vk: u32) -> bool {
    matches!(vk,
        0x08..=0x2F      // backspace, tab, enter, shift/ctrl/alt, pause, caps, esc, space, page/home/end, arrows, ins/del
        | 0x30..=0x5A    // 0-9, A-Z
        | 0x5B..=0x5D    // Win, Win, Menu
        | 0x5F..=0x7B    // sleep, numpad, F1-F12
        | 0x90 | 0x91    // num lock, scroll lock
        | 0xA0..=0xA5    // left/right shift, ctrl, alt
        | 0xBA..=0xC0    // ; = , - . / `
        | 0xDB..=0xDF    // [ \ ] ' and OEM 8
        | 0xE2)          // <> on ISO keyboards
}

/// Fn + keyboard light keys send E0 6F (brighter) and E0 70 (dimmer) on every Nitro and
/// Predator whose codes are known (AN515-58, AN16-42, PH315-52, PHN16-71). Some old Aspires
/// send E0 6F for a dimmer *screen*, so on a laptop of no gaming line it counts only once
/// E0 70 was seen, which those don't use.
#[cfg(any(windows, test))]
fn backlight_key(scan: u32, extended: bool, both: &AtomicBool) -> Option<bool> {
    match (scan & 0xFF, extended) {
        (0x70, true) => {
            both.store(true, Relaxed);
            Some(false)
        }
        (0x6F, true) if both.load(Relaxed) => Some(true),
        _ => None,
    }
}

#[cfg(windows)]
static BACKLIGHT_KEYS: AtomicBool = AtomicBool::new(false);

/// When the hook last saw a keyboard light key (GetTickCount64).
#[cfg(windows)]
static BACKLIGHT_AT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Sends a keyboard light key on, and its release: like the NitroSense key it never reports
/// one, and Windows would hold back the next press while Pulse is in front.
#[cfg(windows)]
fn send_backlight(up: bool, vk: u32, scan: u32, extended: bool) {
    if let Some(tx) = TX.get() {
        let _ = tx.send(KeyEvent::Backlight(up));
        let _ = tx.send(KeyEvent::Release(vk, scan, extended));
    }
}

/// What a special key that reached Pulse's own window is.
#[derive(Debug, PartialEq)]
#[cfg(any(windows, test))]
enum WindowKey {
    Launch,
    Backlight(bool),
    Other,
}

/// The keyboard light keys and the NitroSense key share one key code (0xFF on the AN515-58),
/// so the scan code has to match too.
#[cfg(any(windows, test))]
fn window_key_kind(vk: u32, scan: u32, extended: bool, launch: (u32, u32), seen: &AtomicBool) -> WindowKey {
    if !ordinary_key(vk) {
        if let Some(up) = taught_light(light_code(vk, scan, extended)).or_else(|| backlight_key(scan, extended, seen)) {
            return WindowKey::Backlight(up);
        }
    }
    if launch.0 != 0 && vk == launch.0 && (launch.1 == 0 || launch.1 == scan) { WindowKey::Launch } else { WindowKey::Other }
}

/// A special key pressed while Pulse's window has the focus: these can reach the window
/// without passing the hook. True when it is the NitroSense key.
#[cfg(windows)]
pub fn window_key(vk: u32, scan: u32, extended: bool) -> bool {
    let launch = (LAUNCH_VK.load(Ordering::Relaxed), LAUNCH_SCAN.load(Ordering::Relaxed));
    match window_key_kind(vk, scan, extended, launch, &BACKLIGHT_KEYS) {
        WindowKey::Launch => true,
        WindowKey::Backlight(up) => {
            // the hook, which runs first, may have handled this very press
            let now = unsafe { windows::Win32::System::SystemInformation::GetTickCount64() };
            if now.saturating_sub(BACKLIGHT_AT.load(Ordering::Relaxed)) > 100 {
                send_backlight(up, vk, scan, extended);
            }
            false
        }
        WindowKey::Other => false,
    }
}

#[cfg(windows)]
unsafe extern "system" fn hook(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if code >= 0 {
        let k = unsafe { &*(lp.0 as *const KBDLLHOOKSTRUCT) };
        let down = wp.0 as u32 == WM_KEYDOWN || wp.0 as u32 == WM_SYSKEYDOWN;
        let launch_scan = LAUNCH_SCAN.load(Ordering::Relaxed);
        if let Some(which) = [0x14, 0x90, 0x91].iter().position(|v| *v == k.vkCode) {
            // each press flips it (not the auto-repeat while held); Windows does so after the
            // hook, so what it says now is how it was
            if down && !LOCK_HELD[which].swap(true, Ordering::Relaxed) {
                let on = unsafe { windows::Win32::UI::Input::KeyboardAndMouse::GetKeyState(k.vkCode as i32) } & 1 == 0;
                if which == 0 {
                    CAPS.store(on, Ordering::Relaxed);
                }
                if LOCK_POPUP.load(Ordering::Relaxed) {
                    if let Some(tx) = TX.get() {
                        let _ = tx.send(KeyEvent::Lock(which as u8, on));
                    }
                }
            } else if !down {
                LOCK_HELD[which].store(false, Ordering::Relaxed);
            }
        }
        if for_the_wheel(k, down) {
            return LRESULT(1);
        }
        if down && k.flags.0 & LLKHF_INJECTED_FLAG == 0 && crate::fx::TYPING_ON.load(Ordering::Relaxed) {
            let z = zone_of(k.scanCode, k.flags.0 & 1 != 0);
            crate::fx::KEY_HITS[z].fetch_add(1, Ordering::Relaxed);
        }
        if k.flags.0 & LLKHF_INJECTED_FLAG == 0 && !ordinary_key(k.vkCode) {
            let ext = k.flags.0 & 1 != 0;
            let key = light_code(k.vkCode, k.scanCode, ext);
            let light = LEARN_LIGHT.load(Relaxed);
            if light != 0 && LEARNING.load(Relaxed) {
                if down && LEARNING.swap(false, Relaxed) {
                    if let Some(tx) = TX.get() {
                        let _ = tx.send(KeyEvent::LearnedLight(light == 1, key));
                        let _ = tx.send(KeyEvent::Release(k.vkCode, k.scanCode, ext));
                    }
                }
                return LRESULT(1);
            }
            if let Some(up) = taught_light(key).or_else(|| backlight_key(k.scanCode, ext, &BACKLIGHT_KEYS)) {
                if down {
                    let now = unsafe { windows::Win32::System::SystemInformation::GetTickCount64() };
                    BACKLIGHT_AT.store(now, Ordering::Relaxed);
                    send_backlight(up, k.vkCode, k.scanCode, ext);
                }
                return unsafe { CallNextHookEx(None, code, wp, lp) };
            }
        }
        if k.flags.0 & LLKHF_INJECTED_FLAG == 0 {
            if LEARNING.load(Ordering::Relaxed) && !ordinary_key(k.vkCode) {
                if down {
                    LEARNING.store(false, Ordering::Relaxed);
                    if let Some(tx) = TX.get() {
                        let _ = tx.send(KeyEvent::Learned(k.vkCode, k.scanCode));
                    }
                }
                return LRESULT(1);
            }
            let vk = LAUNCH_VK.load(Ordering::Relaxed);
            // by key code, or by the key's own scan code if Windows reports another code for it
            let by_scan = launch_scan != 0 && k.scanCode == launch_scan && !ordinary_key(k.vkCode);
            if (vk != 0 && k.vkCode == vk) || by_scan {
                let scan = launch_scan;
                if scan == 0 || scan == k.scanCode {
                    if down {
                        if let Some(tx) = TX.get() {
                            let _ = tx.send(KeyEvent::Launch(crate::hold::heard()));
                            let _ = tx.send(KeyEvent::Release(k.vkCode, k.scanCode, k.flags.0 & 1 != 0));
                        }
                    }
                    if LAUNCH_BLOCK.load(Ordering::Relaxed) {
                        return LRESULT(1);
                    }
                }
            }
            // Ctrl+Alt+O overlay, P power mode, E effect, K lights, W wheel (codes compared only, as
            // everywhere in this hook). The left Alt is required, so AltGr+E (€) etc. still type.
            if down && matches!(k.vkCode, 0x4F | 0x50 | 0x45 | 0x4B | 0x57) {
                use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_CONTROL, VK_LMENU, VK_SHIFT};
                let held = |vk: u16| unsafe { GetAsyncKeyState(vk as i32) } as u16 & 0x8000 != 0;
                if held(VK_CONTROL.0) && held(VK_LMENU.0) && !held(VK_SHIFT.0) {
                    let ev = match k.vkCode {
                        0x4F => Some(KeyEvent::Overlay),
                        _ if !SHORTCUTS.load(Ordering::Relaxed) => None,
                        0x50 => Some(KeyEvent::Shortcut(Shortcut::PowerMode)),
                        0x45 => Some(KeyEvent::Shortcut(Shortcut::Effect)),
                        0x57 => Some(KeyEvent::Wheel),
                        _ => Some(KeyEvent::Shortcut(Shortcut::Lights)),
                    };
                    if let Some(ev) = ev {
                        if let Some(tx) = TX.get() {
                            let _ = tx.send(ev);
                        }
                        return LRESULT(1);
                    }
                }
            }
            if BLOCK_WIN.load(Ordering::Relaxed) && matches!(k.vkCode, 0x5B | 0x5C | 0x5D) {
                return LRESULT(1);
            }
        }
    }
    unsafe { CallNextHookEx(None, code, wp, lp) }
}

/// Starts the hook on its own thread (it needs a message loop; it blocks in GetMessage, 0 CPU).
#[cfg(windows)]
pub fn start(tx: Sender<KeyEvent>) {
    let _ = TX.set(tx);
    std::thread::Builder::new()
        .name("keys".into())
        .spawn(|| unsafe {
            use windows::Win32::UI::Input::KeyboardAndMouse::GetKeyState;
            CAPS.store(GetKeyState(0x14) & 1 != 0, Ordering::Relaxed);
            if SetWindowsHookExW(WH_KEYBOARD_LL, Some(hook), None, 0).is_err() {
                crate::log("keyboard hook failed");
                return;
            }
            let mut msg = MSG::default();
            while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        })
        .unwrap();
}

#[cfg(test)]
mod tests {
    use super::{WindowKey, backlight_key, window_key_kind, zone_of};
    use std::sync::atomic::AtomicBool;

    /// AN515-58: all three keys come as key code 0xFF; only the NitroSense key opens and closes Pulse.
    #[test]
    fn keys_in_pulses_window() {
        let seen = AtomicBool::new(true);
        let nitro = (0xFF, 0x75);
        assert_eq!(window_key_kind(0xFF, 0x75, true, nitro, &seen), WindowKey::Launch);
        assert_eq!(window_key_kind(0xFF, 0x70, true, nitro, &seen), WindowKey::Backlight(false));
        assert_eq!(window_key_kind(0xFF, 0x6F, true, nitro, &seen), WindowKey::Backlight(true));
        assert_eq!(window_key_kind(0xFF, 0x33, true, nitro, &seen), WindowKey::Other);
        // known by its key code only: still never a keyboard light key
        assert_eq!(window_key_kind(0xFF, 0x75, true, (0xFF, 0), &seen), WindowKey::Launch);
        assert_eq!(window_key_kind(0xFF, 0x70, true, (0xFF, 0), &seen), WindowKey::Backlight(false));
    }

    #[test]
    fn keyboard_light_keys() {
        let seen = AtomicBool::new(false);
        assert_eq!(backlight_key(0x6F, true, &seen), None, "may be the screen's key");
        assert_eq!(backlight_key(0x70, true, &seen), Some(false));
        assert_eq!(backlight_key(0x6F, true, &seen), Some(true));
        assert_eq!(backlight_key(0x70, false, &seen), None);
    }

    #[test]
    fn taught_light_keys() {
        // a code no test above uses: the taught keys are shared by all tests
        super::set_light_keys([super::light_code(0xFF, 0x77, true), super::light_code(0xE9, 0, false)]);
        let seen = AtomicBool::new(false);
        assert_eq!(window_key_kind(0xFF, 0x77, true, (0xFF, 0x75), &seen), WindowKey::Backlight(true));
        assert_eq!(window_key_kind(0xE9, 0, false, (0, 0), &seen), WindowKey::Backlight(false));
        assert_eq!(super::taught_light(0), None);
        super::set_light_keys([0; 2]);
        assert_eq!(window_key_kind(0xFF, 0x77, true, (0xFF, 0x75), &seen), WindowKey::Other);
    }

    #[test]
    fn keys_map_to_the_four_zones() {
        // left: Esc, Q, A, left Ctrl
        for (s, e) in [(0x01, false), (0x10, false), (0x1E, false), (0x1D, false)] {
            assert_eq!(zone_of(s, e), 0, "{s:#x}");
        }
        // centre-left: T, G, B, Space
        for s in [0x14, 0x22, 0x30, 0x39] {
            assert_eq!(zone_of(s, false), 1, "{s:#x}");
        }
        // centre-right: P, Enter, Backspace, right Shift
        for s in [0x19, 0x1C, 0x0E, 0x36] {
            assert_eq!(zone_of(s, false), 2, "{s:#x}");
        }
        // right: arrows, number pad
        assert_eq!(zone_of(0x48, true), 3);
        assert_eq!(zone_of(0x4D, true), 3);
        assert_eq!(zone_of(0x4C, false), 3);
        assert_eq!(zone_of(0x1C, true), 3);
    }
}
