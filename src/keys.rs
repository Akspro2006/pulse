//! Low-level keyboard hook: NitroSense key -> open Pulse, Win/Menu key lock, key learning.
//! The hook only compares key codes; it never records or stores what is typed.
//! Windows only: on Linux no keyboard hook is installed (the kernel driver owns the
//! NitroSense key), and the settings that need it are hidden.

#[cfg(windows)]
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU32};
#[cfg(windows)]
use std::sync::atomic::Ordering;
use std::sync::mpsc::Sender;
#[cfg(windows)]
use windows::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
#[cfg(windows)]
use windows::Win32::UI::WindowsAndMessaging::*;

#[cfg_attr(not(windows), allow(dead_code))]
pub enum KeyEvent {
    Launch,
    Learned(u32, u32),
    /// An Acer firmware key event (see acpi.rs), raw event bytes.
    Hardware(Vec<u8>),
    /// Ctrl+Alt+O: show or hide the in-game overlay.
    Overlay,
    /// The NitroSense key went down: send the release it never sends (code, scan, extended).
    Release(u32, u32, bool),
}

pub static LAUNCH_VK: AtomicU32 = AtomicU32::new(0);
pub static LAUNCH_SCAN: AtomicU32 = AtomicU32::new(0);
pub static LAUNCH_BLOCK: AtomicBool = AtomicBool::new(false);
pub static BLOCK_WIN: AtomicBool = AtomicBool::new(false);
pub static LEARNING: AtomicBool = AtomicBool::new(false);
#[cfg(windows)]
static TX: OnceLock<Sender<KeyEvent>> = OnceLock::new();

#[cfg(windows)]
const LLKHF_INJECTED_FLAG: u32 = 0x10;

/// Keys every keyboard has (letters, digits, Win, Shift, arrows, F1-F12, punctuation...).
/// While learning the NitroSense key these pass straight through, so a stray press can't
/// turn an everyday key into the Pulse key.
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

#[cfg(windows)]
unsafe extern "system" fn hook(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if code >= 0 {
        let k = unsafe { &*(lp.0 as *const KBDLLHOOKSTRUCT) };
        let down = wp.0 as u32 == WM_KEYDOWN || wp.0 as u32 == WM_SYSKEYDOWN;
        let launch_scan = LAUNCH_SCAN.load(Ordering::Relaxed);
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
                            let _ = tx.send(KeyEvent::Launch);
                            let _ = tx.send(KeyEvent::Release(k.vkCode, k.scanCode, k.flags.0 & 1 != 0));
                        }
                    }
                    if LAUNCH_BLOCK.load(Ordering::Relaxed) {
                        return LRESULT(1);
                    }
                }
            }
            // Ctrl+Alt+O toggles the overlay (codes compared only, as everywhere in this hook)
            if k.vkCode == 0x4F && down {
                use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_CONTROL, VK_MENU};
                let held = |vk: u16| unsafe { GetAsyncKeyState(vk as i32) } as u16 & 0x8000 != 0;
                if held(VK_CONTROL.0) && held(VK_MENU.0) {
                    if let Some(tx) = TX.get() {
                        let _ = tx.send(KeyEvent::Overlay);
                    }
                    return LRESULT(1);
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

#[cfg(not(windows))]
pub fn start(_tx: Sender<KeyEvent>) {}
