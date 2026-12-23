//! Linux: the NitroSense / PredatorSense key.
//!
//! It reaches the laptop twice. On most models it is an ordinary key press, which keys/linux.rs
//! sees. And the firmware tells the kernel's acer-wmi driver, which cycles the power mode and
//! tells programs nothing about a key. But the kernel does announce every firmware (WMI) event, without its
//! contents, over netlink. A WMI event with the power mode changing right after it, and not by
//! Pulse, is that key. With "key opens Pulse" on, Pulse puts the power mode back and opens its
//! window, as on Windows; with it off, the key keeps switching power modes and Pulse follows.

use crate::keys::KeyEvent;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::time::{Duration, Instant};

pub static KEY_OPENS_PULSE: AtomicBool = AtomicBool::new(true);
static LAST: Mutex<Option<Instant>> = Mutex::new(None);

/// A firmware event came in a moment ago: a changed power mode is being looked at here.
pub fn just_pressed() -> bool {
    LAST.lock().unwrap().is_some_and(|t| t.elapsed() < Duration::from_millis(900))
}

const NETLINK_GENERIC: i32 = 16;
const GENL_ID_CTRL: u16 = 16;

fn attrs(mut b: &[u8]) -> Vec<(u16, &[u8])> {
    let mut out = Vec::new();
    while b.len() >= 4 {
        let len = u16::from_ne_bytes([b[0], b[1]]) as usize;
        let kind = u16::from_ne_bytes([b[2], b[3]]) & 0x3fff;
        if len < 4 || len > b.len() {
            break;
        }
        out.push((kind, &b[4..len]));
        b = &b[len.next_multiple_of(4).min(b.len())..];
    }
    out
}

fn get<'a>(a: &[(u16, &'a [u8])], kind: u16) -> Option<&'a [u8]> {
    a.iter().find(|(k, _)| *k == kind).map(|(_, v)| *v)
}

/// Attributes of each generic netlink message in a packet, with the message type.
fn messages(b: &[u8]) -> Vec<(u16, Vec<(u16, &[u8])>)> {
    let mut out = Vec::new();
    let mut at = 0;
    while at + 20 <= b.len() {
        let len = u32::from_ne_bytes(b[at..at + 4].try_into().unwrap()) as usize;
        if len < 20 || at + len > b.len() {
            break;
        }
        out.push((u16::from_ne_bytes([b[at + 4], b[at + 5]]), attrs(&b[at + 20..at + len])));
        at += len.next_multiple_of(4);
    }
    out
}

/// "wmi" events carry struct acpi_genl_event { char device_class[20]; char bus_id[15]; u32 type, data }.
fn is_wmi(event: &[u8]) -> bool {
    event.starts_with(b"wmi\0")
}

struct Sock(i32);
impl Drop for Sock {
    fn drop(&mut self) {
        unsafe { libc::close(self.0) };
    }
}

fn recv(s: &Sock, b: &mut [u8]) -> Option<usize> {
    let n = unsafe { libc::recv(s.0, b.as_mut_ptr() as *mut _, b.len(), 0) };
    (n > 0).then_some(n as usize)
}

/// Joins the kernel's "acpi_event" group.
fn open() -> Result<Sock, String> {
    let err = |what: &str| format!("{what}: {}", std::io::Error::last_os_error());
    let s = Sock(unsafe { libc::socket(libc::AF_NETLINK, libc::SOCK_RAW | libc::SOCK_CLOEXEC, NETLINK_GENERIC) });
    if s.0 < 0 {
        return Err(err("socket"));
    }
    // CTRL_CMD_GETFAMILY (3) with CTRL_ATTR_FAMILY_NAME (2)
    let name = b"acpi_event\0";
    let mut m = Vec::new();
    let total = 20 + 4 + name.len().next_multiple_of(4);
    m.extend_from_slice(&(total as u32).to_ne_bytes());
    m.extend_from_slice(&GENL_ID_CTRL.to_ne_bytes());
    m.extend_from_slice(&1u16.to_ne_bytes()); // NLM_F_REQUEST
    m.extend_from_slice(&[0; 8]);
    m.extend_from_slice(&[3, 1, 0, 0]);
    m.extend_from_slice(&((4 + name.len()) as u16).to_ne_bytes());
    m.extend_from_slice(&2u16.to_ne_bytes());
    m.extend_from_slice(name);
    m.resize(total, 0);
    if unsafe { libc::send(s.0, m.as_ptr() as *const _, m.len(), 0) } < 0 {
        return Err(err("send"));
    }
    let mut b = [0u8; 8192];
    let n = recv(&s, &mut b).ok_or_else(|| err("receive"))?;
    // CTRL_ATTR_MCAST_GROUPS (7): each with CTRL_ATTR_MCAST_GRP_ID (2)
    let msgs = messages(&b[..n]);
    let groups = msgs.first().and_then(|(_, a)| get(a, 7)).ok_or("this kernel doesn't announce ACPI events")?;
    let id = attrs(groups).first().and_then(|(_, g)| get(&attrs(g), 2)).and_then(|v| v.get(..4)).map(|v| u32::from_ne_bytes(v.try_into().unwrap())).ok_or("no event group")?;
    let r = unsafe { libc::setsockopt(s.0, 270, 1, &id as *const _ as *const _, 4) }; // SOL_NETLINK, ADD_MEMBERSHIP
    if r < 0 { Err(err("join")) } else { Ok(s) }
}

pub fn start(tx: Sender<KeyEvent>) {
    let _ = std::thread::Builder::new().name("acpi".into()).spawn(move || {
        let s = match open() {
            Ok(s) => s,
            Err(e) => return crate::log(&format!("hardware key events unavailable: {e}")),
        };
        crate::log("listening for firmware events");
        let mut b = [0u8; 8192];
        while let Some(n) = recv(&s, &mut b) {
            // ACPI_GENL_ATTR_EVENT (1)
            if !messages(&b[..n]).iter().any(|(_, a)| get(a, 1).is_some_and(is_wmi)) {
                continue;
            }
            *LAST.lock().unwrap() = Some(Instant::now());
            // the driver needs a moment to switch the mode
            for _ in 0..6 {
                std::thread::sleep(Duration::from_millis(60));
                let undo = KEY_OPENS_PULSE.load(Ordering::Relaxed);
                if crate::hw::mode_key_pressed(undo) {
                    if undo && tx.send(KeyEvent::Hardware(vec![0x07, 0x05])).is_err() {
                        return;
                    }
                    break;
                }
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_wmi_event() {
        let mut ev = vec![0u8; 44];
        ev[..3].copy_from_slice(b"wmi");
        let mut m = Vec::new();
        m.extend_from_slice(&(20u32 + 4 + 44).to_ne_bytes());
        m.extend_from_slice(&30u16.to_ne_bytes());
        m.extend_from_slice(&[0; 14]);
        m.extend_from_slice(&48u16.to_ne_bytes());
        m.extend_from_slice(&1u16.to_ne_bytes());
        m.extend_from_slice(&ev);
        let got = messages(&m);
        assert_eq!(got.len(), 1);
        assert!(is_wmi(get(&got[0].1, 1).unwrap()));
        assert!(!is_wmi(b"battery\0"));
        // cut short or garbled: nothing, no panic
        assert!(messages(&m[..30]).is_empty());
    }

    /// The kernel really has the group and lets anyone listen (GitHub Actions).
    #[test]
    fn joins_the_group() {
        if std::env::var_os("PULSE_TEST_NETLINK").is_some() {
            open().unwrap();
        }
    }
}
