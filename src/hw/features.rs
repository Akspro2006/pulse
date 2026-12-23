//! What only some Acer gaming laptops have: Turbo and Eco modes, a GPU mode switch, USB
//! charging while off, the start-up sound, a light bar and a lid logo.
//!
//! The calls are the same on Windows and Linux; only `exec` and `apge` differ (win.rs,
//! linux.rs). The rules here: read first and offer a control only where the firmware gives a
//! sensible answer, and read back after every write, so Pulse never claims something that
//! didn't happen. Byte layouts and where they come from: docs/firmware.md.

use super::{Acer, Profile};

const M_SET_LED: u32 = 2;
const M_GET_LED: u32 = 4;
const M_SET_RGB_KB: u32 = 6;
const M_SET_LED_COLOUR: u32 = 12;
const M_GET_LED_COLOUR: u32 = 13;
const M_SET_KB_BACKLIGHT: u32 = 20;
const M_SET_MISC: u32 = 22;
const M_GET_MISC: u32 = 23;

const MISC_GPU_MODE: u8 = 0x02;
const MISC_OC_1: u8 = 0x05;
const MISC_BOOT_SOUND: u8 = 0x06;
const MISC_OC_2: u8 = 0x07;
const MISC_GPU_MODE_CAPABLE: u8 = 0x09;
const MISC_MODES: u8 = 0x0A;
const MISC_MODE: u8 = 0x0B;

/// The device function interface (APGeAction)
pub(super) const APGE_SET: u32 = 1;
pub(super) const APGE_GET: u32 = 2;

/// USB charging while off: battery level it stops at -> the firmware's answer
const USB: [(u8, u64); 4] = [(0, 0x0A_1F00), (10, 0x0A_0F00), (20, 0x14_0F00), (30, 0x1E_0F00)];

/// What this laptop has, found once at start-up.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize)]
pub struct Features {
    /// the power modes it takes, gentlest first
    pub modes: Vec<Profile>,
    /// a 2020 Predator without power modes: Turbo is a switch that also sets the fans
    pub old_turbo: bool,
    pub gpu_mode: bool,
    pub usb_charging: bool,
    pub boot_sound: bool,
    /// the firmware can switch the keyboard light off after 30 seconds without a key press
    pub light_timeout: bool,
    /// a lid logo and a rear light bar behind the firmware (others are USB devices, lights.rs)
    pub logo: bool,
    pub bar: bool,
}

/// The firmware's mode bits, gentlest first. An answer without Balanced isn't believed.
pub(super) fn modes_from(mask: u8) -> Option<Vec<Profile>> {
    if mask & 1 << 1 == 0 {
        return None;
    }
    Some([(6, Profile::Eco), (0, Profile::Quiet), (1, Profile::Balanced), (4, Profile::Performance), (5, Profile::Turbo)].into_iter().filter(|(b, _)| mask & 1 << b != 0).map(|(_, p)| p).collect())
}

pub(super) fn profile_code(p: Profile) -> u8 {
    match p {
        Profile::Quiet => 0,
        Profile::Balanced => 1,
        Profile::Performance => 4,
        Profile::Turbo => 5,
        Profile::Eco => 6,
    }
}

pub(super) fn profile_from_code(c: u8) -> Option<Profile> {
    Some(match c {
        0 => Profile::Quiet,
        1 => Profile::Balanced,
        4 => Profile::Performance,
        5 => Profile::Turbo,
        6 => Profile::Eco,
        _ => return None,
    })
}

/// (NVIDIA only, hybrid) numbers of the GPU modes. Acer laptops number them in two ways
/// (1 NVIDIA only, 2 hybrid, 3 automatic; or 1 and 2 hybrid, 3 NVIDIA only), so Pulse works
/// it out from the number now and which GPU drives the laptop's own screen.
pub fn gpu_codes(now: u8, nvidia_drives_screen: bool) -> Option<(u8, u8)> {
    match (now, nvidia_drives_screen) {
        (1, true) => Some((1, 2)),
        (2, false) => Some((1, 2)),
        (3, false) => Some((1, 3)),
        (1, false) | (3, true) => Some((3, 1)),
        _ => None,
    }
}

fn first8(b: [u8; 64]) -> u64 {
    u64::from_le_bytes(b[..8].try_into().unwrap())
}

impl Acer {
    fn read(&self, method: u32, input: u32) -> Option<u64> {
        self.exec(method, &input.to_le_bytes()).ok().map(first8)
    }

    /// A setting's value, if the firmware knows it.
    fn misc(&self, id: u8) -> Option<u8> {
        self.read(M_GET_MISC, id as u32).filter(|v| v & 0xFF == 0).map(|v| (v >> 8) as u8)
    }

    pub(super) fn set_misc(&self, id: u8, v: u8) -> Result<(), String> {
        let r = first8(self.exec(M_SET_MISC, &((v as u64) << 8 | id as u64).to_le_bytes())?);
        if r & 0xFF != 0 { Err(format!("setting {id:#x} = {v} rejected ({r:#x})")) } else { Ok(()) }
    }

    /// Writes a setting and reads it back (some models take a moment).
    fn set_misc_checked(&self, id: u8, v: u8) -> Result<(), String> {
        self.set_misc(id, v)?;
        self.settled(|| self.misc(id) == Some(v))
    }

    fn settled(&self, ok: impl Fn() -> bool) -> Result<(), String> {
        for ms in [0, 120, 320] {
            std::thread::sleep(std::time::Duration::from_millis(ms));
            if ok() {
                return Ok(());
            }
        }
        Err("the laptop didn't take the setting".into())
    }

    pub(super) fn fw_modes(&self) -> Option<Vec<Profile>> {
        modes_from(self.misc(MISC_MODES)?)
    }

    pub(super) fn fw_profile(&self) -> Option<Profile> {
        profile_from_code(self.misc(MISC_MODE)?)
    }

    pub(super) fn fw_set_profile(&self, p: Profile) -> Result<(), String> {
        self.set_misc(MISC_MODE, profile_code(p))
    }

    /// Asks the firmware what this laptop has. Reads only.
    pub fn features(&self, product: &str) -> Features {
        let predator = product.to_uppercase().contains("PREDATOR");
        let mut f = Features { modes: self.modes(predator), ..Default::default() };
        if f.modes.is_empty() && product.contains("PH315-53") && self.read(M_GET_LED, 1).is_some_and(|v| v & 0xFF == 0) {
            f.old_turbo = true;
            f.modes = vec![Profile::Balanced, Profile::Turbo];
        }
        f.gpu_mode = self.misc(MISC_GPU_MODE_CAPABLE).is_some_and(|c| c & 3 == 3) && self.gpu_mode().is_some();
        f.usb_charging = self.usb_charging().is_some();
        f.boot_sound = self.boot_sound().is_some();
        f.light_timeout = self.light_timeout().is_some();
        f.bar = product.contains("PH16-71");
        f.logo = predator && !f.bar && self.logo().is_some_and(|l| l != [0; 5]);
        f
    }

    /// The raw answers behind `features`, for the log (and for reports from other models).
    pub fn feature_log(&self) -> String {
        let m = |id| self.misc(id).map(|v| format!("{v:#04x}")).unwrap_or("-".into());
        let hex = |v: Option<u64>| v.map(|v| format!("{v:#x}")).unwrap_or("-".into());
        format!(
            "modes {} now {}, gpu switch {} now {}, boot sound {}, usb {}, light timeout {}, led {}, logo {:?}",
            m(MISC_MODES),
            m(MISC_MODE),
            m(MISC_GPU_MODE_CAPABLE),
            m(MISC_GPU_MODE),
            m(MISC_BOOT_SOUND),
            hex(self.apge_get(0x4)),
            hex(self.apge_get(0x88401)),
            hex(self.read(M_GET_LED, 1)),
            self.logo()
        )
    }

    // ---------------------------------------------------------------- Turbo on old Predators
    pub fn set_old_turbo(&self, on: bool) -> Result<(), String> {
        self.exec(M_SET_LED, &(if on { 0x1_0001u64 } else { 1 }).to_le_bytes())?;
        let v = if on { 2 } else { 0 };
        self.set_misc(MISC_OC_1, v)?;
        self.set_misc(MISC_OC_2, v)
    }

    // ---------------------------------------------------------------- GPU mode
    /// The firmware's number for the GPU mode (see `gpu_codes`).
    pub fn gpu_mode(&self) -> Option<u8> {
        self.misc(MISC_GPU_MODE).filter(|v| (1..=3).contains(v))
    }

    /// Takes effect when the laptop restarts.
    pub fn set_gpu_mode(&self, code: u8) -> Result<(), String> {
        if !(1..=3).contains(&code) {
            return Err(format!("no GPU mode {code}"));
        }
        self.set_misc_checked(MISC_GPU_MODE, code)
    }

    // ---------------------------------------------------------------- start-up sound
    pub fn boot_sound(&self) -> Option<bool> {
        self.misc(MISC_BOOT_SOUND).filter(|v| *v <= 1).map(|v| v == 1)
    }

    pub fn set_boot_sound(&self, on: bool) -> Result<(), String> {
        self.set_misc_checked(MISC_BOOT_SOUND, on as u8)
    }

    // ---------------------------------------------------------------- USB charging while off
    fn apge_get(&self, what: u32) -> Option<u64> {
        self.apge(APGE_GET, &what.to_le_bytes()).ok().map(first8)
    }

    /// 0 off, else the battery level (%) at which charging a phone stops.
    pub fn usb_charging(&self) -> Option<u8> {
        let v = self.apge_get(0x4)?;
        USB.iter().find(|u| u.1 == v).map(|u| u.0)
    }

    pub fn set_usb_charging(&self, level: u8) -> Result<(), String> {
        let v = USB.iter().find(|u| u.0 == level).ok_or("no such level")?.1;
        self.apge(APGE_SET, &(v | 4).to_le_bytes())?;
        self.settled(|| self.usb_charging() == Some(level))
    }

    // ---------------------------------------------------------------- keyboard light, off when idle
    /// The firmware's own "off after 30 seconds without a key press".
    pub fn light_timeout(&self) -> Option<bool> {
        timeout_from(self.apge_get(0x88401)?)
    }

    pub fn set_light_timeout(&self, on: bool) -> Result<(), String> {
        if self.light_timeout() == Some(on) {
            return Ok(());
        }
        self.apge(APGE_SET, &timeout_input(on).to_le_bytes())?;
        self.settled(|| self.light_timeout() == Some(on))
    }

    // ---------------------------------------------------------------- lid logo and light bar
    /// red, green, blue, brightness (0..100), on (0 / 1)
    pub fn logo(&self) -> Option<[u8; 5]> {
        let o = self.exec(M_GET_LED_COLOUR, &1u64.to_le_bytes()).ok()?;
        (o[0] == 0 && o[4] <= 100 && o[5] <= 1).then(|| o[1..6].try_into().unwrap())
    }

    pub fn set_logo(&self, v: [u8; 5]) -> Result<(), String> {
        let v = [v[0], v[1], v[2], v[3].min(100), v[4].min(1)];
        self.exec(M_SET_LED_COLOUR, &[1, v[0], v[1], v[2], v[3], v[4]])?;
        let mut gate = [0u8; 16];
        gate[0] = v[4];
        gate[9] = 2; // the logo (1 is the keyboard)
        self.exec(M_SET_KB_BACKLIGHT, &gate).map(|_| ())
    }

    /// The rear light bar of the PH16-71: left, centre, right. Slow, so only on changes.
    pub fn set_bar(&self, zones: [[u8; 3]; 3], brightness: u8) -> Result<(), String> {
        self.exec(M_SET_LED, &BAR_ON)?;
        let mut b = [0u8; 16];
        b[2] = brightness.min(100);
        b[8] = 3;
        b[9] = 2;
        self.exec(M_SET_KB_BACKLIGHT, &b)?;
        for (z, c) in zones.iter().enumerate() {
            let v = (c[0] as u64) << 8 | (c[1] as u64) << 16 | (c[2] as u64) << 24 | 0x08 << 32 | (1u64 << z) << 40;
            self.exec(M_SET_RGB_KB, &v.to_le_bytes())?;
        }
        Ok(())
    }

    // ---------------------------------------------------------------- keyboard
    /// mode: 0 the zones' own colours, 1 breathing, 2 neon, 3 wave, 4 shifting, 5 zoom.
    /// speed 1..9, brightness 0..100, direction 1 = right-to-left, 2 = left-to-right.
    pub fn set_kb_effect(&self, mode: u8, speed: u8, brightness: u8, direction: u8, rgb: [u8; 3]) -> Result<(), String> {
        crate::lights::keyboard_effect(mode, speed, brightness, direction, rgb);
        // per-key keyboards are USB devices: the firmware takes the call and nothing happens
        if crate::lights::has_keyboard() { Ok(()) } else { self.fw_set_kb_effect(mode, speed, brightness, direction, rgb) }
    }

    /// zone 0..4 (left to right)
    pub fn set_zone(&self, zone: usize, rgb: [u8; 3]) -> Result<(), String> {
        crate::lights::keyboard_zone(zone, rgb);
        if crate::lights::has_keyboard() { Ok(()) } else { self.fw_set_zone(zone, rgb) }
    }
}

/// The answer: a status (0 good), and in byte 5 the seconds, 0 for never.
fn timeout_from(v: u64) -> Option<bool> {
    let b = v.to_le_bytes();
    (b[0] == 0).then_some(b[5] != 0)
}

fn timeout_input(on: bool) -> u64 {
    0x88402 | if on { 30 << 40 } else { 0 }
}

const BAR_ON: [u8; 12] = [0x10, 0, 0, 0, 0, 0, 0xFF, 0xFF, 0xFF, 0x15, 0, 0];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mode_bits() {
        use Profile::*;
        assert_eq!(modes_from(0x13), Some(vec![Quiet, Balanced, Performance]));
        assert_eq!(modes_from(0x33), Some(vec![Quiet, Balanced, Performance, Turbo]));
        assert_eq!(modes_from(0x73), Some(vec![Eco, Quiet, Balanced, Performance, Turbo]));
        assert_eq!(modes_from(0), None);
        for p in [Eco, Quiet, Balanced, Performance, Turbo] {
            assert_eq!(profile_from_code(profile_code(p)), Some(p));
        }
    }

    #[test]
    fn light_timeout_numbers() {
        // as measured on an ANV15-52: 30 seconds and lit, never, and "not supported"
        assert_eq!(timeout_from(u64::from_le_bytes([0, 0, 8, 0, 0, 30, 0, 0])), Some(true));
        assert_eq!(timeout_from(u64::from_le_bytes([0, 0, 8, 0, 0, 0, 0, 0])), Some(false));
        assert_eq!(timeout_from(0xE1), None);
        assert_eq!((timeout_input(true), timeout_input(false)), (0x1E00_0008_8402, 0x88402));
    }

    #[test]
    fn gpu_mode_numbers() {
        for now in 1..=3 {
            for nv in [true, false] {
                if let Some((only, hybrid)) = gpu_codes(now, nv) {
                    // the number now is the one for what the screen shows
                    assert_eq!(if nv { only } else { hybrid }, now);
                    assert_ne!(only, hybrid);
                }
            }
        }
    }
}
