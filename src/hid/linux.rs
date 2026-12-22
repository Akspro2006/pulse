use super::Found;
use std::fs::{File, OpenOptions};
use std::io::Write;
use std::os::fd::AsRawFd;
use std::os::unix::fs::OpenOptionsExt;

/// "HID_ID=0003:000005AF:0000667B" in a hidraw device's uevent file
fn ids(uevent: &str) -> Option<(u16, u16)> {
    let id = uevent.lines().find_map(|l| l.strip_prefix("HID_ID="))?;
    let mut p = id.split(':').skip(1).map(|h| u32::from_str_radix(h, 16));
    Some((p.next()?.ok()? as u16, p.next()?.ok()? as u16))
}

/// The usage page a report descriptor starts with (06 lo hi, or 05 page).
fn usage_page(d: &[u8]) -> Option<u16> {
    match d {
        [0x06, lo, hi, ..] => Some(u16::from_le_bytes([*lo, *hi])),
        [0x05, p, ..] => Some(*p as u16),
        _ => None,
    }
}

/// Devices whose vendor, product and usage page `want` accepts (sysfs only, nothing opened).
pub fn find(want: impl Fn(u16, u16, u16) -> bool) -> Vec<Found> {
    let mut out: Vec<Found> = std::fs::read_dir("/sys/class/hidraw")
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let dev = e.path().join("device");
            let (vid, pid) = ids(&std::fs::read_to_string(dev.join("uevent")).ok()?)?;
            let usage_page = usage_page(&std::fs::read(dev.join("report_descriptor")).ok()?)?;
            let path = format!("/dev/{}", e.file_name().to_string_lossy());
            want(vid, pid, usage_page).then_some(Found { path, vid, pid, usage_page, feature_len: 0, output_len: 0 })
        })
        .collect();
    out.sort_by(|a, b| a.path.cmp(&b.path));
    out
}

pub struct Hid(File);

/// _IOC(read | write, 'H', nr, len)
fn ioc(nr: u64, len: usize) -> u64 {
    3 << 30 | (len as u64) << 16 | (b'H' as u64) << 8 | nr
}

impl Hid {
    pub fn open(f: &Found) -> Result<Hid, String> {
        OpenOptions::new().read(true).write(true).custom_flags(libc::O_CLOEXEC).open(&f.path).map(Hid).map_err(|e| format!("{}: {e}", f.path))
    }

    /// `report` starts with the report's number.
    pub fn set_feature(&self, report: &[u8]) -> Result<(), String> {
        let mut b = report.to_vec();
        if unsafe { libc::ioctl(self.0.as_raw_fd(), ioc(6, b.len()) as _, b.as_mut_ptr()) } < 0 { Err(format!("feature report: {}", std::io::Error::last_os_error())) } else { Ok(()) }
    }

    pub fn get_feature(&self, id: u8, len: usize) -> Result<Vec<u8>, String> {
        let mut b = vec![0u8; len];
        b[0] = id;
        if unsafe { libc::ioctl(self.0.as_raw_fd(), ioc(7, len) as _, b.as_mut_ptr()) } < 0 { Err(format!("feature read: {}", std::io::Error::last_os_error())) } else { Ok(b) }
    }

    pub fn write(&self, report: &[u8]) -> Result<(), String> {
        (&self.0).write_all(report).map_err(|e| format!("write: {e}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_what_the_kernel_says() {
        assert_eq!(ids("DRIVER=hid-generic\nHID_ID=0003:000005AF:0000667B\nHID_NAME=ACER Keyboard\n"), Some((0x05AF, 0x667B)));
        assert_eq!(ids("DRIVER=x\n"), None);
        assert_eq!(usage_page(&[0x06, 0x02, 0xFF, 0x09]), Some(0xFF02));
        assert_eq!(usage_page(&[0x05, 0x59, 0x09]), Some(0x59));
        assert_eq!(ioc(6, 9), 0xC009_4806);
    }
}
