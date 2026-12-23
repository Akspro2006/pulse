//! Which Acer gaming laptop this is, and what it can do.
//!
//! Every Nitro, Nitro V, Predator (Helios, Helios Neo, Triton) and ALG laptop exposes the
//! same Acer gaming firmware interface (AcerGamingFunction, 7A4DDFE7-...), so fans, power
//! modes, sensors and keyboard lighting all go through the same calls. What differs is
//! which of them a model has. Pulse finds that out in three steps, most trusted first:
//!   1. Acer's own per-model settings, written by NitroSense / PredatorSense / AcerSense
//!      setup under HKLM\SOFTWARE\OEM\<app> (e.g. RGB_Keyboard_Support).
//!   2. The firmware's own answers: which sensors it reports, whether it accepts the
//!      power-mode and keyboard-colour calls.
//!   3. The model table below, for what the firmware can't tell us.
//! See docs/models.md for the families and what is known about each.
//! On Linux step 1 doesn't exist (no Acer app), the product name comes from DMI, and the
//! keyboard counts as controllable only when the gkbbl device is there (docs/linux.md).

use crate::hw::{Acer, Features, Profile};
use std::sync::OnceLock;
#[cfg(windows)]
use windows::Win32::System::Registry::*;
#[cfg(windows)]
use windows::core::HSTRING;

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
pub enum Keyboard {
    /// four RGB zones, set one by one (most Nitro and Predator Helios / Neo / Triton)
    FourZone,
    /// per-key RGB (Predator Helios 16 / 18, Triton 17 X): Pulse drives it as four zones
    PerKey,
    /// one colour (white, red or blue) with adjustable brightness (some Nitro 5, perhaps Nitro Lite)
    SingleColour,
    /// one colour, and only the keyboard's own Fn key sets its brightness (Nitro V): the firmware
    /// refuses every light setting except "off after 30 seconds"
    OwnKey,
    /// no backlight control through the firmware
    None,
}

impl Keyboard {
    /// 0 four colour zones, 1 one colour, 2 none, 3 per-key, 4 set by its own key (for the UI)
    pub fn ui(self) -> i32 {
        match self {
            Keyboard::FourZone => 0,
            Keyboard::SingleColour => 1,
            Keyboard::None => 2,
            Keyboard::PerKey => 3,
            Keyboard::OwnKey => 4,
        }
    }
    /// Pulse can change its light at all.
    pub fn settable(self) -> bool {
        !matches!(self, Keyboard::None | Keyboard::OwnKey)
    }
    pub fn zones(self) -> bool {
        matches!(self, Keyboard::FourZone | Keyboard::PerKey)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
pub enum Family {
    Nitro,
    NitroV,
    NitroLite,
    PredatorHelios,
    PredatorHeliosNeo,
    PredatorTriton,
    Alg,
    Other,
}

#[derive(Clone, Debug, serde::Serialize)]
pub struct Machine {
    /// "Nitro AN515-58", as the firmware names it
    pub product: String,
    /// a friendlier name for the title bar: "Nitro 5 AN515-58"
    pub name: String,
    pub family: Family,
    pub keyboard: Keyboard,
    /// where the keyboard answer came from: "acer", "firmware", "driver" (Linux), "table"
    pub keyboard_source: &'static str,
    pub cpu_fan: bool,
    pub gpu_fan: bool,
    pub sys_temp: bool,
    /// Quiet / Balanced / Performance through the firmware's platform-profile setting
    pub profiles: bool,
    /// fan modes and speeds can be set (always on Windows; on Linux when the driver offers it)
    pub fan_control: bool,
    /// what only some models have: Turbo, Eco, GPU mode, USB charging...
    pub features: Features,
    /// Acer's own control app for this model
    pub acer_app: &'static str,
}

static MACHINE: OnceLock<Machine> = OnceLock::new();

/// What was detected at start-up (a safe default before that, or without the firmware).
pub fn get() -> &'static Machine {
    MACHINE.get_or_init(|| detect(None))
}

/// Detects once, with the firmware open. Later calls return the same answer.
pub fn init(acer: Option<&Acer>) -> &'static Machine {
    let m = MACHINE.get_or_init(|| {
        let mut m = detect(acer);
        // for development: see how Pulse looks with another keyboard
        match std::env::var("PULSE_KEYBOARD").as_deref() {
            Ok("one") => m.keyboard = Keyboard::SingleColour,
            Ok("perkey") => m.keyboard = Keyboard::PerKey,
            Ok("none") => m.keyboard = Keyboard::None,
            Ok("own") => m.keyboard = Keyboard::OwnKey,
            _ => {}
        }
        // and with every feature a model can have
        if std::env::var("PULSE_FEATURES").as_deref() == Ok("all") {
            m.features = Features { modes: vec![Profile::Eco, Profile::Quiet, Profile::Balanced, Profile::Performance, Profile::Turbo], old_turbo: false, gpu_mode: true, usb_charging: true, boot_sound: true, light_timeout: true, logo: true, bar: true };
            m.profiles = true;
            crate::lights::pretend();
            if std::env::args().any(|a| a == "--demo") {
                m.name = "Predator demo".into();
            }
        }
        m
    });
    crate::log(&format!(
        "machine: {} ({:?}), keyboard {:?} from {}, fans cpu {} gpu {}, fan control {}, power modes {}, {}",
        m.product, m.family, m.keyboard, m.keyboard_source, m.cpu_fan, m.gpu_fan, m.fan_control, m.profiles, m.acer_app
    ));
    if let Some(a) = acer {
        crate::log(&format!("features: {}", a.feature_log()));
    }
    m
}

/// The power modes this laptop takes, gentlest first.
pub fn modes() -> &'static [Profile] {
    &get().features.modes
}

/// The mode after (or before) this one, round and round.
pub fn next_mode(now: Profile, by: i32) -> Profile {
    let all = modes();
    if all.is_empty() {
        return now;
    }
    let at = all.iter().position(|p| *p == now).or_else(|| all.iter().position(|p| *p == Profile::Balanced)).unwrap_or(0) as i32;
    all[(at + by).rem_euclid(all.len() as i32) as usize]
}

#[cfg(windows)]
fn reg_str(root: HKEY, path: &str, name: &str) -> Option<String> {
    let mut buf = [0u16; 256];
    let mut len = (buf.len() * 2) as u32;
    let r = unsafe {
        RegGetValueW(root, &HSTRING::from(path), &HSTRING::from(name), RRF_RT_REG_SZ, None, Some(buf.as_mut_ptr() as *mut _), Some(&mut len))
    };
    r.is_ok().then(|| String::from_utf16_lossy(&buf[..(len as usize / 2).saturating_sub(1)]).trim().to_string())
}

#[cfg(windows)]
fn reg_dword(root: HKEY, path: &str, name: &str) -> Option<u32> {
    let mut v = 0u32;
    let mut len = 4u32;
    let r = unsafe { RegGetValueW(root, &HSTRING::from(path), &HSTRING::from(name), RRF_RT_REG_DWORD, None, Some(&mut v as *mut _ as *mut _), Some(&mut len)) };
    r.is_ok().then_some(v)
}

/// The Acer app's per-model settings key, if its setup ever ran on this laptop.
#[cfg(windows)]
fn acer_oem_key() -> Option<(&'static str, String)> {
    for app in ["NitroSense", "PredatorSense", "AcerSense"] {
        let path = format!("SOFTWARE\\OEM\\{app}");
        let mut k = HKEY::default();
        if unsafe { RegOpenKeyExW(HKEY_LOCAL_MACHINE, &HSTRING::from(path.as_str()), Some(0), KEY_READ, &mut k) }.is_ok() {
            unsafe {
                let _ = RegCloseKey(k);
            }
            return Some((app, path));
        }
    }
    None
}

pub fn family_of(product: &str) -> Family {
    let p = product.to_uppercase();
    let has = |s: &str| p.contains(s);
    if has("ANV") || has("NITRO V") {
        Family::NitroV
    } else if has("NL1") || has("NITRO LITE") {
        Family::NitroLite
    } else if has("PHN") || has("HELIOS NEO") {
        Family::PredatorHeliosNeo
    } else if has("PT") && has("PREDATOR") || has("TRITON") || p.starts_with("PT") {
        Family::PredatorTriton
    } else if has("PH") || has("HELIOS") || has("PREDATOR") {
        Family::PredatorHelios
    } else if has("AN") || has("NITRO") {
        Family::Nitro
    } else if has("ALG") || has("AL15G") || has("AL16G") || has("AL14G") || has("AL17G") {
        Family::Alg
    } else {
        Family::Other
    }
}

/// The keyboard Acer fitted to each line, from spec sheets and owners' reports.
/// Only used when neither Acer's settings nor the firmware answer. Some lines ship in
/// several versions (e.g. a Nitro 5 with red keys and one with RGB), which is why the
/// other two sources come first.
pub fn keyboard_from_table(product: &str) -> Option<Keyboard> {
    let p = product.to_uppercase();
    let any = |list: &[&str]| list.iter().any(|s| p.contains(s));
    if any(&["PH16-", "PH18-", "PTX17", "PH18P"]) {
        return Some(Keyboard::PerKey);
    }
    if any(&["ANV15-", "ANV14-", "NL16-", "NL15-", "AN515-42", "AN515-43", "AN515-44", "AN517-51"]) {
        return Some(Keyboard::SingleColour);
    }
    if any(&[
        "AN515-45", "AN515-46", "AN515-47", "AN515-52", "AN515-54", "AN515-55", "AN515-56", "AN515-57", "AN515-58", "AN517-52", "AN517-53",
        "AN517-54", "AN517-55", "AN715-", "AN16-", "AN17-", "AN18-", "AN14-", "PH315-", "PH317-", "PH517-", "PHN14", "PHN16", "PHN18", "PT14-",
        "PT314", "PT315", "PT515", "PT516", "AL15G", "AL16G",
    ]) {
        return Some(Keyboard::FourZone);
    }
    None
}

/// A one-colour keyboard that only its own key can set. `answers`: whether the firmware accepts
/// the question for its light settings (None: not asked, or no clear answer). On the Nitro V the
/// firmware refused it on an ANV15-52, and on another one setting it changed nothing, so there the
/// model decides, whatever the firmware says.
fn own_key(found: Keyboard, product: &str, family: Family, answers: Option<bool>) -> Keyboard {
    let nitro_v = family == Family::NitroV;
    match found {
        Keyboard::SingleColour if nitro_v || answers == Some(false) => Keyboard::OwnKey,
        Keyboard::None if nitro_v && keyboard_from_table(product) == Some(Keyboard::SingleColour) => Keyboard::OwnKey,
        k => k,
    }
}

/// Linux: no Acer app, so no per-model settings of its own.
#[cfg(not(windows))]
fn acer_oem_key() -> Option<(&'static str, String)> {
    None
}

#[cfg(not(windows))]
fn acer_rgb_setting(_path: &str) -> Option<u32> {
    None
}

#[cfg(windows)]
fn acer_rgb_setting(path: &str) -> Option<u32> {
    reg_dword(HKEY_LOCAL_MACHINE, path, "RGB_Keyboard_Support")
}

#[cfg(not(windows))]
fn product_name() -> String {
    std::fs::read_to_string("/sys/class/dmi/id/product_name").map(|s| s.trim().to_string()).ok().filter(|s| !s.is_empty()).unwrap_or_else(|| "Acer laptop".into())
}

/// The model, e.g. "Nitro AN515-58". Read from the firmware's own SMBIOS table first: the
/// registry copy (HKLM\HARDWARE\DESCRIPTION\System\BIOS) can be changed by other software,
/// e.g. tools that make PredatorSense run on a Nitro, and then shows a code that isn't a model.
#[cfg(windows)]
fn product_name() -> String {
    let bios = "HARDWARE\\DESCRIPTION\\System\\BIOS";
    let firmware = smbios_product().filter(|p| !p.trim().is_empty());
    let registry = reg_str(HKEY_LOCAL_MACHINE, bios, "SystemProductName").filter(|p| !p.trim().is_empty());
    if let (Some(f), Some(r)) = (&firmware, &registry) {
        if f.trim() != r.trim() {
            crate::log(&format!("model: firmware says {f:?}, registry says {r:?}"));
        }
    }
    [firmware.clone(), registry.clone()]
        .into_iter()
        .flatten()
        .find(|p| looks_like_acer_model(p))
        .or(firmware)
        .or(registry)
        .map(|p| p.trim().to_string())
        .unwrap_or_else(|| "Acer laptop".into())
}

/// "Nitro AN515-58", "Predator PHN16-71", "ANV15-51", "AL15G-52": a line prefix, digits, a dash.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn looks_like_acer_model(p: &str) -> bool {
    let u = p.to_uppercase();
    let words: Vec<&str> = u.split(|c: char| c.is_whitespace()).collect();
    words.iter().any(|w| {
        let Some((head, tail)) = w.split_once('-') else { return false };
        let letters: String = head.chars().take_while(|c| c.is_ascii_alphabetic()).collect();
        let digits = &head[letters.len()..];
        ["AN", "ANV", "PH", "PHN", "PT", "PTX", "NL", "AL", "AG"].contains(&letters.as_str())
            && !digits.is_empty()
            && digits.chars().all(|c| c.is_ascii_alphanumeric())
            && tail.chars().next().is_some_and(|c| c.is_ascii_digit())
    })
}

/// SMBIOS "System Information" (type 1) product name, straight from the firmware.
#[cfg(windows)]
fn smbios_product() -> Option<String> {
    use windows::Win32::System::SystemInformation::{GetSystemFirmwareTable, RSMB};
    let n = unsafe { GetSystemFirmwareTable(RSMB, 0, None) } as usize;
    if n < 8 {
        return None;
    }
    let mut buf = vec![0u8; n];
    if unsafe { GetSystemFirmwareTable(RSMB, 0, Some(&mut buf)) } as usize != n {
        return None;
    }
    // RawSMBIOSData: 4 bytes of version, a u32 length, then the structures
    let len = u32::from_le_bytes(buf[4..8].try_into().ok()?) as usize;
    let table = buf.get(8..8 + len.min(n - 8))?;
    let mut i = 0;
    while i + 4 <= table.len() {
        let (kind, hlen) = (table[i], table[i + 1] as usize);
        if hlen < 4 || i + hlen > table.len() {
            return None;
        }
        // the strings follow the formatted part, each ending in 0; the set ends in 0 0
        // (just 0 0 when there are none)
        let start = i + hlen;
        let mut end = start;
        while end + 1 < table.len() && !(table[end] == 0 && table[end + 1] == 0) {
            end += 1;
        }
        if end + 1 >= table.len() {
            return None;
        }
        let strings: Vec<String> = table[start..end]
            .split(|b| *b == 0)
            .filter(|s| !s.is_empty())
            .map(|s| String::from_utf8_lossy(s).into_owned())
            .collect();
        let j = end + 2;
        if kind == 1 && hlen > 5 {
            let idx = table[i + 5] as usize;
            return idx.checked_sub(1).and_then(|k| strings.get(k).cloned());
        }
        if kind == 127 {
            return None;
        }
        i = j;
    }
    None
}

fn friendly(product: &str, family: Family) -> String {
    // "Nitro AN515-58" -> "Nitro 5 AN515-58"; others are already friendly
    let p = product.trim();
    match family {
        Family::Nitro if p.contains("AN515") || p.contains("AN517") => p.replacen("Nitro ", "Nitro 5 ", 1),
        Family::Nitro if p.contains("AN715") => p.replacen("Nitro ", "Nitro 7 ", 1),
        _ => p.to_string(),
    }
}

/// Whether a firmware event 07 04 is a button of its own: Turbo on Predators, the power mode key
/// on Nitros that have Turbo. On the rest it is the NitroSense key (as Linux's acer-wmi has it).
#[cfg_attr(not(windows), allow(dead_code))]
pub fn has_turbo_button() -> bool {
    let m = get();
    m.product.to_uppercase().contains("PREDATOR") || m.features.modes.contains(&Profile::Turbo)
}

/// What Acer's app is called on this laptop: the one that is installed, else the one its family
/// comes with. The settings key alone says little: setups leave AcerSense's behind on a Nitro V,
/// which has NitroSense.
fn which_app(packages: &[String], oem: Option<&'static str>, family: Family) -> &'static str {
    let usual = match family {
        Family::PredatorHelios | Family::PredatorHeliosNeo | Family::PredatorTriton => "PredatorSense",
        Family::Nitro | Family::NitroV | Family::NitroLite => "NitroSense",
        Family::Alg => "AcerSense",
        Family::Other => oem.unwrap_or("NitroSense"),
    };
    let there = |app: &str| packages.iter().any(|p| p.to_lowercase().contains(&app.to_lowercase()));
    if there(usual) {
        return usual;
    }
    ["NitroSense", "PredatorSense", "AcerSense"].into_iter().find(|a| there(a)).unwrap_or(usual)
}

#[cfg(not(windows))]
fn installed_packages() -> Vec<String> {
    Vec::new()
}

/// Names of the Store apps on this laptop, e.g. "ULICTekInc.NitroSenseforNotebook_5.0.1327.0_x64__...":
/// those that came with it, and those people added.
#[cfg(windows)]
fn installed_packages() -> Vec<String> {
    const STORE: &str = "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Appx\\AppxAllUserStore";
    let mut out = reg_keys(&format!("{STORE}\\Applications"));
    for user in reg_keys(STORE).into_iter().filter(|k| k.starts_with("S-1-")) {
        out.extend(reg_keys(&format!("{STORE}\\{user}")));
    }
    out
}

/// The keys right under one in HKEY_LOCAL_MACHINE.
#[cfg(windows)]
fn reg_keys(path: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut k = HKEY::default();
    unsafe {
        if RegOpenKeyExW(HKEY_LOCAL_MACHINE, &HSTRING::from(path), Some(0), KEY_READ, &mut k).is_err() {
            return out;
        }
        for i in 0.. {
            let mut name = [0u16; 256];
            let mut len = name.len() as u32;
            if RegEnumKeyExW(k, i, Some(windows::core::PWSTR(name.as_mut_ptr())), &mut len, None, None, None, None).is_err() {
                break;
            }
            out.push(String::from_utf16_lossy(&name[..len as usize]));
        }
        let _ = RegCloseKey(k);
    }
    out
}

fn detect(acer: Option<&Acer>) -> Machine {
    let product = product_name();
    let family = family_of(&product);
    let oem = acer_oem_key();
    let acer_app = which_app(&installed_packages(), oem.as_ref().map(|o| o.0), family);

    // 1. Acer's own per-model settings
    let mut keyboard = None;
    let mut source = "table";
    if let Some((_, path)) = &oem {
        if let Some(rgb) = acer_rgb_setting(path) {
            let table = keyboard_from_table(&product);
            keyboard = Some(if rgb != 0 {
                if table == Some(Keyboard::PerKey) { Keyboard::PerKey } else { Keyboard::FourZone }
            } else {
                Keyboard::SingleColour
            });
            source = "acer";
        }
    }

    // 2. the firmware's answers
    let mut features = Features { modes: vec![Profile::Quiet, Profile::Balanced, Profile::Performance], ..Default::default() };
    let (mut cpu_fan, mut gpu_fan, mut sys_temp, mut profiles, mut fan_control) = (true, true, true, true, true);
    if let Some(a) = acer {
        if let Some(bits) = a.supported_sensors() {
            cpu_fan = bits & (1 << 1) != 0 || bits == 0;
            gpu_fan = bits & (1 << 5) != 0 || bits == 0;
            sys_temp = bits & (1 << 2) != 0 || bits == 0;
        }
        features = a.features(&product);
        profiles = !features.modes.is_empty();
        fan_control = a.fan_control();
        // Linux without Pulse's driver: the keyboard is only reachable through the gkbbl
        // module's devices, whatever the model has; without them Pulse can't light it.
        #[cfg(target_os = "linux")]
        if !a.driver() {
            let table = keyboard_from_table(&product);
            keyboard = Some(if a.rgb_zones_answer() {
                table.filter(|k| *k != Keyboard::None).unwrap_or(Keyboard::FourZone)
            } else if a.backlight_answer() == Some(true) {
                Keyboard::SingleColour
            } else {
                Keyboard::None
            });
            source = "driver";
        }
        if keyboard.is_none() {
            if a.rgb_zones_answer() {
                keyboard = Some(keyboard_from_table(&product).filter(|k| *k == Keyboard::PerKey).unwrap_or(Keyboard::FourZone));
                source = "firmware";
            } else if a.backlight_answer() == Some(true) {
                keyboard = Some(Keyboard::SingleColour);
                source = "firmware";
            }
        }
    }

    // 3. the table, then the most common case
    let keyboard = keyboard.or_else(|| keyboard_from_table(&product)).unwrap_or(if acer.is_some() { Keyboard::None } else { Keyboard::FourZone });
    let answers = if keyboard == Keyboard::SingleColour { acer.and_then(|a| a.backlight_answer()) } else { None };
    let keyboard = own_key(keyboard, &product, family, answers);
    Machine {
        name: friendly(&product, family),
        product,
        family,
        keyboard,
        keyboard_source: source,
        cpu_fan,
        gpu_fan,
        sys_temp,
        profiles,
        fan_control,
        features,
        acer_app,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_app_that_is_installed() {
        let v = |p: &[&str]| p.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let five = v(&["Microsoft.Paint_1.0_x64__8wekyb3d8bbwe", "ULICTekInc.NitroSenseforNotebook_5.0.1327.0_x64__nt9dgb7efx6bt"]);
        // a Nitro V, whatever settings key a setup left behind
        for oem in [None, Some("AcerSense"), Some("NitroSense")] {
            assert_eq!(which_app(&five, oem, Family::NitroV), "NitroSense");
            assert_eq!(which_app(&[], oem, Family::NitroV), "NitroSense");
        }
        assert_eq!(which_app(&v(&["AcerIncorporated.AcerSenseforNotebook_5.1"]), None, Family::NitroLite), "AcerSense");
        assert_eq!(which_app(&v(&["AcerIncorporated.PredatorSenseV30_3.0.3198.0_neutral"]), None, Family::PredatorHelios), "PredatorSense");
        assert_eq!(which_app(&[], None, Family::PredatorHeliosNeo), "PredatorSense");
        assert_eq!(which_app(&[], None, Family::Alg), "AcerSense");
        assert_eq!(which_app(&[], Some("AcerSense"), Family::Other), "AcerSense");
        assert_eq!(family_of("Nitro ANV15-51"), Family::NitroV);
        #[cfg(windows)]
        println!("here: {:?}", installed_packages().into_iter().filter(|p| p.to_lowercase().contains("sense")).collect::<Vec<_>>());
    }

    #[test]
    fn keyboards_only_their_own_key_sets() {
        use Keyboard::{FourZone, OwnKey, SingleColour};
        let v = |k, p: &str, a| own_key(k, p, family_of(p), a);
        // a Nitro V, whatever the firmware answers, and without Pulse's Linux driver
        for a in [None, Some(false), Some(true)] {
            assert_eq!(v(SingleColour, "Nitro ANV15-51", a), OwnKey);
            assert_eq!(v(SingleColour, "Nitro ANV16-41", a), OwnKey);
        }
        assert_eq!(v(Keyboard::None, "Nitro ANV15-52", None), OwnKey);
        // an ANV16 can have colours: "none" stays "can't reach it", and zones stay zones
        assert_eq!(v(Keyboard::None, "Nitro ANV16-41", None), Keyboard::None);
        assert_eq!(v(FourZone, "Nitro ANV16-71", Some(false)), FourZone);
        // others: only when the firmware clearly refuses
        assert_eq!(v(SingleColour, "Nitro AN515-43", Some(false)), OwnKey);
        assert_eq!(v(SingleColour, "Nitro AN515-43", Some(true)), SingleColour);
        assert_eq!(v(SingleColour, "Nitro AN515-43", None), SingleColour);
        assert!(!OwnKey.settable() && !Keyboard::None.settable() && SingleColour.settable() && !OwnKey.zones());
    }

    #[test]
    fn acer_model_names() {
        for good in ["Nitro AN515-58", "Predator PHN16-71", "Nitro ANV15-51", "AL15G-52", "Predator PH315-54", "Predator PTX17-71"] {
            assert!(looks_like_acer_model(good), "{good}");
        }
        for bad in ["N9JX1", "To be filled by O.E.M.", "Acer laptop", "", "Nitro 5"] {
            assert!(!looks_like_acer_model(bad), "{bad}");
        }
    }

    #[cfg(windows)]
    #[test]
    fn firmware_model() {
        // prints what this machine's firmware reports (cargo test -- --nocapture)
        println!("SMBIOS product: {:?}, chosen: {:?}", smbios_product(), product_name());
    }
}
