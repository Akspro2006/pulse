use super::Found;
use windows::Win32::Devices::DeviceAndDriverInstallation::{CM_GET_DEVICE_INTERFACE_LIST_PRESENT, CM_Get_Device_Interface_List_SizeW, CM_Get_Device_Interface_ListW, CR_SUCCESS};
use windows::Win32::Devices::HumanInterfaceDevice::*;
use windows::Win32::Foundation::{CloseHandle, GENERIC_READ, GENERIC_WRITE, HANDLE, WAIT_OBJECT_0};
use windows::Win32::Storage::FileSystem::{CreateFileW, FILE_FLAG_OVERLAPPED, FILE_FLAGS_AND_ATTRIBUTES, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING, WriteFile};
use windows::Win32::System::IO::{CancelIo, GetOverlappedResult, OVERLAPPED};
use windows::Win32::System::Threading::{CreateEventW, WaitForSingleObject};
use windows::core::{HSTRING, PCWSTR};

fn create(path: &str, access: u32, flags: FILE_FLAGS_AND_ATTRIBUTES) -> Option<HANDLE> {
    unsafe { CreateFileW(&HSTRING::from(path), access, FILE_SHARE_READ | FILE_SHARE_WRITE, None, OPEN_EXISTING, flags, None) }.ok()
}

/// Devices whose vendor, product and usage page `want` accepts. Looking opens them without
/// any access, which only answers what they are.
pub fn find(want: impl Fn(u16, u16, u16) -> bool) -> Vec<Found> {
    let mut out = Vec::new();
    let mut list = Vec::new();
    unsafe {
        let guid = HidD_GetHidGuid();
        let mut n = 0u32;
        if CM_Get_Device_Interface_List_SizeW(&mut n, &guid, PCWSTR::null(), CM_GET_DEVICE_INTERFACE_LIST_PRESENT) != CR_SUCCESS {
            return out;
        }
        list.resize(n as usize + 1, 0u16);
        if CM_Get_Device_Interface_ListW(&guid, PCWSTR::null(), &mut list, CM_GET_DEVICE_INTERFACE_LIST_PRESENT) != CR_SUCCESS {
            return out;
        }
    }
    for p in list.split(|c| *c == 0).filter(|p| !p.is_empty()) {
        let path = String::from_utf16_lossy(p);
        let Some(h) = create(&path, 0, FILE_FLAGS_AND_ATTRIBUTES(0)) else { continue };
        unsafe {
            let mut a = HIDD_ATTRIBUTES { Size: std::mem::size_of::<HIDD_ATTRIBUTES>() as u32, ..Default::default() };
            let mut data = PHIDP_PREPARSED_DATA::default();
            if HidD_GetAttributes(h, &mut a) && HidD_GetPreparsedData(h, &mut data) {
                let mut c = HIDP_CAPS::default();
                if HidP_GetCaps(data, &mut c) == HIDP_STATUS_SUCCESS && want(a.VendorID, a.ProductID, c.UsagePage) {
                    out.push(Found { path, vid: a.VendorID, pid: a.ProductID, usage_page: c.UsagePage, feature_len: c.FeatureReportByteLength as usize, output_len: c.OutputReportByteLength as usize });
                }
                HidD_FreePreparsedData(data);
            }
            let _ = CloseHandle(h);
        }
    }
    out
}

pub struct Hid {
    h: HANDLE,
    event: HANDLE,
    feature_len: usize,
    output_len: usize,
}

// plain kernel handles, used by the lights thread only
unsafe impl Send for Hid {}

impl Drop for Hid {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.h);
            let _ = CloseHandle(self.event);
        }
    }
}

fn padded(report: &[u8], len: usize) -> Vec<u8> {
    let mut b = report.to_vec();
    b.resize(len.max(report.len()), 0);
    b
}

impl Hid {
    pub fn open(f: &Found) -> Result<Hid, String> {
        let h = create(&f.path, GENERIC_READ.0 | GENERIC_WRITE.0, FILE_FLAG_OVERLAPPED).ok_or_else(|| format!("open: {}", std::io::Error::last_os_error()))?;
        let event = match unsafe { CreateEventW(None, true, false, None) } {
            Ok(e) => e,
            Err(e) => {
                let _ = unsafe { CloseHandle(h) };
                return Err(e.to_string());
            }
        };
        Ok(Hid { h, event, feature_len: f.feature_len, output_len: f.output_len })
    }

    /// `report` starts with the report's number.
    pub fn set_feature(&self, report: &[u8]) -> Result<(), String> {
        let b = padded(report, self.feature_len);
        if unsafe { HidD_SetFeature(self.h, b.as_ptr() as *const _, b.len() as u32) } { Ok(()) } else { Err(format!("feature report: {}", std::io::Error::last_os_error())) }
    }

    pub fn get_feature(&self, id: u8, len: usize) -> Result<Vec<u8>, String> {
        let mut b = padded(&[id], self.feature_len.max(len));
        if unsafe { HidD_GetFeature(self.h, b.as_mut_ptr() as *mut _, b.len() as u32) } {
            b.truncate(len);
            Ok(b)
        } else {
            Err(format!("feature read: {}", std::io::Error::last_os_error()))
        }
    }

    /// An output report. Gives up after half a second, so an unplugged device can't hang Pulse.
    pub fn write(&self, report: &[u8]) -> Result<(), String> {
        let b = padded(report, self.output_len);
        unsafe {
            let mut o = OVERLAPPED { hEvent: self.event, ..Default::default() };
            let started = WriteFile(self.h, Some(&b), None, Some(&mut o));
            if let Err(e) = started {
                if e.code() != windows::Win32::Foundation::ERROR_IO_PENDING.to_hresult() {
                    return Err(format!("write: {e}"));
                }
            }
            let late = WaitForSingleObject(self.event, 500) != WAIT_OBJECT_0;
            if late {
                let _ = CancelIo(self.h);
            }
            // waits for the cancelled write too: `o` and `b` must outlive it
            let mut n = 0;
            GetOverlappedResult(self.h, &o, &mut n, true).map_err(|e| format!("write: {e}"))
        }
    }
}
