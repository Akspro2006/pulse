//! Acer hardware key events. The NitroSense key does not always arrive as a normal key press:
//! the firmware reports it through the Acer WMI event classes, which is also what wakes the
//! Predator Service to start NitroSense. Pulse listens to the same events.
//! Each listener thread blocks inside WMI until an event arrives (no polling, no CPU).
//! Linux: acer-wmi takes the event and switches the power mode; acpi/linux.rs notices that
//! and turns it back into the key press it was.

#[cfg(windows)]
use crate::keys::KeyEvent;
#[cfg(windows)]
use std::sync::mpsc::Sender;
#[cfg(windows)]
use windows::Win32::System::Com::*;
#[cfg(windows)]
use windows::Win32::System::Ole::{SafeArrayAccessData, SafeArrayGetLBound, SafeArrayGetUBound, SafeArrayUnaccessData};
#[cfg(windows)]
use windows::Win32::System::Variant::{VARIANT, VT_ARRAY, VT_UI1, VariantClear};
#[cfg(windows)]
use windows::Win32::System::Wmi::*;
#[cfg(windows)]
use windows::core::{BSTR, PCWSTR, w};

#[cfg(windows)]
const CLASSES: [&str; 2] = ["APGeEvent", "AcerGenericEvent"];

#[cfg(windows)]
pub fn start(tx: Sender<KeyEvent>) {
    for class in CLASSES {
        let tx = tx.clone();
        let _ = std::thread::Builder::new().name(format!("acpi-{class}")).spawn(move || {
            if let Err(e) = unsafe { listen(class, &tx) } {
                crate::log(&format!("hardware key events ({class}) unavailable: {e}"));
            }
        });
    }
}

#[cfg(windows)]
unsafe fn listen(class: &str, tx: &Sender<KeyEvent>) -> windows::core::Result<()> {
    unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
        let loc: IWbemLocator = CoCreateInstance(&WbemLocator, None, CLSCTX_INPROC_SERVER)?;
        let svc = loc.ConnectServer(&BSTR::from("ROOT\\WMI"), &BSTR::new(), &BSTR::new(), &BSTR::new(), 0, &BSTR::new(), None)?;
        // 10 = RPC_C_AUTHN_WINNT, 0 = RPC_C_AUTHZ_NONE
        CoSetProxyBlanket(&svc, 10, 0, PCWSTR::null(), RPC_C_AUTHN_LEVEL_CALL, RPC_C_IMP_LEVEL_IMPERSONATE, None, EOAC_NONE)?;
        let events = svc.ExecNotificationQuery(
            &BSTR::from("WQL"),
            &BSTR::from(format!("SELECT * FROM {class}")),
            WBEM_FLAG_RETURN_IMMEDIATELY | WBEM_FLAG_FORWARD_ONLY,
            None,
        )?;
        crate::log(&format!("listening for {class}"));
        loop {
            let mut objs = [None];
            let mut n = 0u32;
            events.Next(WBEM_INFINITE, &mut objs, &mut n).ok()?;
            let Some(obj) = objs[0].take() else { continue };
            let mut v = VARIANT::default();
            if obj.Get(w!("EventDetail"), 0, &mut v, None, None).is_ok() {
                let bytes = variant_bytes(&v);
                let _ = VariantClear(&mut v);
                let _ = tx.send(KeyEvent::Hardware(bytes));
            }
        }
    }
}

#[cfg(windows)]
unsafe fn variant_bytes(v: &VARIANT) -> Vec<u8> {
    unsafe {
        let inner = &v.Anonymous.Anonymous;
        if inner.vt != VT_ARRAY | VT_UI1 {
            return Vec::new();
        }
        let sa = inner.Anonymous.parray;
        if sa.is_null() {
            return Vec::new();
        }
        let (Ok(lo), Ok(hi)) = (SafeArrayGetLBound(sa, 1), SafeArrayGetUBound(sa, 1)) else { return Vec::new() };
        let len = (hi - lo + 1).max(0) as usize;
        let mut p = std::ptr::null_mut();
        if SafeArrayAccessData(sa, &mut p).is_err() {
            return Vec::new();
        }
        let out = std::slice::from_raw_parts(p as *const u8, len.min(64)).to_vec();
        let _ = SafeArrayUnaccessData(sa);
        out
    }
}

/// The part of an event that identifies the key: event type and key number.
pub fn signature(bytes: &[u8]) -> Vec<u8> {
    bytes.iter().take(2).copied().collect()
}

/// Event types that are never a key press (charger plugged / unplugged).
pub fn is_key_like(bytes: &[u8]) -> bool {
    !bytes.is_empty() && bytes[0] != 0x08
}

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
pub use linux::{KEY_OPENS_PULSE, just_pressed, start};
