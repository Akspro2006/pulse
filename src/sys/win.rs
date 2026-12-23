//! Windows integration (the Windows side of sys.rs): sticky keys, start-with-Windows task, power mode, app shortcuts.

use crate::hw::Profile;
use std::os::windows::process::CommandExt;
use std::process::Command;
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows::Win32::System::Registry::{HKEY, HKEY_LOCAL_MACHINE, KEY_READ, RRF_NOEXPAND, RRF_RT_REG_EXPAND_SZ, RRF_RT_REG_SZ, RegCloseKey, RegEnumKeyExW, RegGetValueW, RegOpenKeyExW};
use windows::Win32::UI::Accessibility::{SKF_HOTKEYACTIVE, SKF_STICKYKEYSON, STICKYKEYS};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{GUID, PCSTR, w};

const NO_WINDOW: u32 = 0x0800_0000;
const TASK_NAME: &str = "Pulse Control Center";

// ---------------------------------------------------------------- sticky keys
/// "Sticky keys" on = the Shift x5 shortcut is allowed (Windows default).
pub fn sticky_keys_enabled() -> bool {
    let mut sk = STICKYKEYS { cbSize: std::mem::size_of::<STICKYKEYS>() as u32, ..Default::default() };
    unsafe {
        let _ = SystemParametersInfoW(SPI_GETSTICKYKEYS, sk.cbSize, Some(&mut sk as *mut _ as *mut _), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0));
    }
    sk.dwFlags.0 & SKF_HOTKEYACTIVE.0 != 0
}

pub fn set_sticky_keys(on: bool) {
    let mut sk = STICKYKEYS { cbSize: std::mem::size_of::<STICKYKEYS>() as u32, ..Default::default() };
    unsafe {
        let _ = SystemParametersInfoW(SPI_GETSTICKYKEYS, sk.cbSize, Some(&mut sk as *mut _ as *mut _), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0));
        if on {
            sk.dwFlags.0 |= SKF_HOTKEYACTIVE.0;
        } else {
            sk.dwFlags.0 &= !(SKF_HOTKEYACTIVE.0 | SKF_STICKYKEYSON.0);
        }
        let _ = SystemParametersInfoW(SPI_SETSTICKYKEYS, sk.cbSize, Some(&mut sk as *mut _ as *mut _), SPIF_UPDATEINIFILE | SPIF_SENDCHANGE);
    }
}

// ---------------------------------------------------------------- start-up task
// One scheduled task, "Pulse Control Center", runs the installed Pulse as administrator:
// at sign-in when "Start with Windows" is on, and on demand when Pulse is opened from the
// Start menu (the installed exe runs without admin rights and starts the task instead).
// A task started by its owner needs no UAC prompt.

/// The task's settings as Windows reports them (empty if there is no task).
fn task_xml() -> String {
    let o = Command::new("schtasks").args(["/Query", "/TN", TASK_NAME, "/XML"]).creation_flags(NO_WINDOW).output();
    let Ok(o) = o else { return String::new() };
    if !o.status.success() {
        return String::new();
    }
    // schtasks writes UTF-16 or the console code page depending on Windows' version
    if o.stdout.len() > 1 && o.stdout.iter().skip(1).step_by(2).take(64).all(|b| *b == 0) {
        let u: Vec<u16> = o.stdout.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
        String::from_utf16_lossy(&u)
    } else {
        String::from_utf8_lossy(&o.stdout).into_owned()
    }
}

pub fn task_exists() -> bool {
    Command::new("schtasks").args(["/Query", "/TN", TASK_NAME]).creation_flags(NO_WINDOW).output().map(|o| o.status.success()).unwrap_or(false)
}

/// "Start with Windows": the task has its sign-in trigger.
pub fn autostart_enabled() -> bool {
    task_xml().contains("LogonTrigger")
}

/// Starts the installed Pulse through the task (as administrator, no prompt).
pub fn run_task() -> bool {
    Command::new("schtasks").args(["/Run", "/TN", TASK_NAME]).creation_flags(NO_WINDOW).output().map(|o| o.status.success()).unwrap_or(false)
}

pub fn remove_task() {
    run("schtasks", &["/Delete", "/TN", TASK_NAME, "/F"]);
}

/// The person signed in to this session as DOMAIN\name, even when this process runs
/// elevated under another administrator's account.
pub fn session_user() -> String {
    use windows::Win32::System::RemoteDesktop::{WTS_CURRENT_SERVER_HANDLE, WTS_CURRENT_SESSION, WTSDomainName, WTSFreeMemory, WTSQuerySessionInformationW, WTSUserName};
    let q = |class| unsafe {
        let mut p = windows::core::PWSTR::null();
        let mut n = 0u32;
        if WTSQuerySessionInformationW(Some(WTS_CURRENT_SERVER_HANDLE), WTS_CURRENT_SESSION, class, &mut p, &mut n).is_ok() && !p.is_null() {
            let v = p.to_string().unwrap_or_default();
            WTSFreeMemory(p.0 as *mut _);
            v
        } else {
            String::new()
        }
    };
    let (user, domain) = (q(WTSUserName), q(WTSDomainName));
    if user.is_empty() {
        return std::env::var("USERDOMAIN").unwrap_or_default() + "\\" + &std::env::var("USERNAME").unwrap_or_default();
    }
    format!("{domain}\\{user}")
}

/// Writes the task. `at_sign_in` adds the sign-in trigger ("Start with Windows").
/// Runs even on battery, never times out, and restarts Pulse if it stops with an error.
pub fn set_autostart(at_sign_in: bool) -> Result<(), String> {
    let exe = if installed_exe().exists() { installed_exe() } else { std::env::current_exe().map_err(|e| e.to_string())? };
    let user = xml_escape(&session_user());
    let trigger = if at_sign_in {
        format!("<Triggers><LogonTrigger><Enabled>true</Enabled><UserId>{user}</UserId></LogonTrigger></Triggers>")
    } else {
        String::new()
    };
    let xml = format!(
        r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <RegistrationInfo><Description>Pulse - fans, power modes and keyboard lighting. Runs Pulse as administrator without a permission prompt.</Description></RegistrationInfo>
  {trigger}
  <Principals><Principal id="Author"><UserId>{user}</UserId><LogonType>InteractiveToken</LogonType><RunLevel>HighestAvailable</RunLevel></Principal></Principals>
  <Settings>
    <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
    <AllowStartOnDemand>true</AllowStartOnDemand>
    <ExecutionTimeLimit>PT0S</ExecutionTimeLimit>
    <RestartOnFailure><Interval>PT1M</Interval><Count>10</Count></RestartOnFailure>
    <Priority>5</Priority>
  </Settings>
  <Actions Context="Author"><Exec><Command>"{exe}"</Command><Arguments>--tray</Arguments></Exec></Actions>
</Task>"#,
        exe = xml_escape(&exe.display().to_string())
    );
    let path = std::env::temp_dir().join(format!("pulse-task-{}.xml", std::process::id()));
    let mut bytes = vec![0xFF, 0xFE];
    for u in xml.encode_utf16() {
        bytes.extend_from_slice(&u.to_le_bytes());
    }
    std::fs::write(&path, bytes).map_err(|e| e.to_string())?;
    let o = Command::new("schtasks")
        .args(["/Create", "/TN", TASK_NAME, "/XML"])
        .arg(&path)
        .arg("/F")
        .creation_flags(NO_WINDOW)
        .output()
        .map_err(|e| e.to_string())?;
    let _ = std::fs::remove_file(&path);
    if o.status.success() { Ok(()) } else { Err(String::from_utf8_lossy(&o.stderr).trim().to_string()) }
}

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

// ---------------------------------------------------------------- elevation
pub fn is_elevated() -> bool {
    use windows::Win32::Foundation::{CloseHandle, HANDLE};
    use windows::Win32::Security::{GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation};
    use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
    unsafe {
        let mut tok = HANDLE::default();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut tok).is_err() {
            return false;
        }
        let mut e = TOKEN_ELEVATION::default();
        let mut len = 0u32;
        let ok = GetTokenInformation(tok, TokenElevation, Some(&mut e as *mut _ as *mut _), std::mem::size_of::<TOKEN_ELEVATION>() as u32, &mut len).is_ok();
        let _ = CloseHandle(tok);
        ok && e.TokenIsElevated != 0
    }
}

/// Starts this exe again as administrator; Windows shows its permission prompt.
/// False if it couldn't start (for example the person chose No).
pub fn relaunch_elevated(args: &str) -> bool {
    use windows::Win32::UI::Shell::ShellExecuteW;
    let Ok(me) = std::env::current_exe() else { return false };
    let r = unsafe {
        ShellExecuteW(None, w!("runas"), &windows::core::HSTRING::from(me.as_os_str()), &windows::core::HSTRING::from(args), None, SW_SHOWNORMAL)
    };
    r.0 as isize > 32
}

/// This exe is the copy in Program Files.
pub fn running_installed_copy() -> bool {
    std::env::current_exe().map(|me| same_file(&me, &installed_exe())).unwrap_or(false)
}

// ---------------------------------------------------------------- Windows power mode
/// Mirrors the Acer mode into Windows' power mode slider (efficiency / balanced / best performance).
pub fn set_windows_power_mode(p: Profile) {
    let guid = match p {
        Profile::Quiet | Profile::Eco => GUID::from_u128(0x961cc777_2547_4f9d_8174_7d86181b8a7a),
        Profile::Balanced => GUID::zeroed(),
        Profile::Performance | Profile::Turbo => GUID::from_u128(0xded574b5_45a0_4f42_8737_46345c09c238),
    };
    unsafe {
        if let Ok(lib) = LoadLibraryW(w!("powrprof.dll")) {
            if let Some(f) = GetProcAddress(lib, PCSTR(b"PowerSetActiveOverlayScheme\0".as_ptr())) {
                let f: unsafe extern "system" fn(*const GUID) -> u32 = std::mem::transmute(f);
                f(&guid);
            }
        }
    }
}

// ---------------------------------------------------------------- app shortcuts
pub fn launch_app(aumid: &str) {
    let _ = Command::new("explorer.exe").arg(format!("shell:AppsFolder\\{aumid}")).spawn();
}

/// Windows' "Animation effects" setting (Settings > Accessibility > Visual effects).
pub fn animations_enabled() -> bool {
    let mut on: i32 = 1;
    unsafe {
        let _ = SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, Some(&mut on as *mut _ as *mut _), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0));
    }
    on != 0
}

/// How long a held key waits before it repeats: Windows' "Repeat delay".
pub fn repeat_delay() -> std::time::Duration {
    let mut step: u32 = 1;
    unsafe {
        let _ = SystemParametersInfoW(SPI_GETKEYBOARDDELAY, 0, Some(&mut step as *mut _ as *mut _), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0));
    }
    std::time::Duration::from_millis(250 * (step.min(3) as u64 + 1))
}

// ---------------------------------------------------------------- install location
/// Pulse lives in Program Files so the elevated start-up task runs a copy only admins can change.
pub fn installed_exe() -> std::path::PathBuf {
    let pf = std::env::var_os("ProgramFiles").map(std::path::PathBuf::from).unwrap_or_else(|| r"C:\Program Files".into());
    pf.join("Pulse").join("pulse.exe")
}

fn same_file(a: &std::path::Path, b: &std::path::Path) -> bool {
    match (a.canonicalize(), b.canonicalize()) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    }
}

/// Copies this exe to Program Files\Pulse (the setup does this). A copy that is still
/// running is renamed out of the way (Windows allows renaming a running exe) and removed on
/// a later start.
pub fn install_files() -> Result<(), String> {
    let me = std::env::current_exe().map_err(|e| e.to_string())?;
    let target = installed_exe();
    if same_file(&me, &target) {
        return Ok(());
    }
    let mine = std::fs::read(&me).map_err(|e| e.to_string())?;
    let dir = target.parent().unwrap();
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    if target.exists() {
        let mut done = false;
        for _ in 0..10 {
            if std::fs::remove_file(&target).is_ok() {
                done = true;
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(300));
        }
        if !done {
            let old = dir.join("pulse.old.exe");
            let _ = std::fs::remove_file(&old);
            std::fs::rename(&target, &old).map_err(|e| format!("Pulse in Program Files is in use: {e}"))?;
        }
    }
    std::fs::write(&target, &mine).map_err(|e| e.to_string())?;
    let programdata = std::env::var("ProgramData").unwrap_or_else(|_| r"C:\ProgramData".into());
    let lnk = format!(r"{programdata}\Microsoft\Windows\Start Menu\Programs\Pulse.lnk");
    let script = format!(
        "$s=(New-Object -ComObject WScript.Shell).CreateShortcut('{lnk}');$s.TargetPath='{exe}';$s.Description='Fans, power modes and keyboard lighting';$s.Save()",
        exe = target.display()
    );
    let _ = Command::new("powershell").args(["-NoProfile", "-NonInteractive", "-Command", &script]).creation_flags(NO_WINDOW).output();
    Ok(())
}

const UNINSTALL_KEY: &str = r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\Pulse";

/// The entry in Settings > Apps > Installed apps, whose Uninstall runs `pulse.exe --uninstall`.
pub fn register_uninstall() {
    let exe = installed_exe().display().to_string();
    let dir = installed_exe().parent().unwrap().display().to_string();
    let kb = std::fs::metadata(installed_exe()).map(|m| m.len() / 1024).unwrap_or(15000).to_string();
    let vals: [(&str, &str, String); 9] = [
        ("DisplayName", "REG_SZ", "Pulse".into()),
        ("DisplayVersion", "REG_SZ", env!("CARGO_PKG_VERSION").into()),
        ("Publisher", "REG_SZ", "Pulse".into()),
        ("DisplayIcon", "REG_SZ", format!("{exe},0")),
        ("InstallLocation", "REG_SZ", dir),
        ("UninstallString", "REG_SZ", format!("\"{exe}\" --uninstall")),
        ("NoModify", "REG_DWORD", "1".into()),
        ("NoRepair", "REG_DWORD", "1".into()),
        ("EstimatedSize", "REG_DWORD", kb),
    ];
    for (name, kind, data) in vals {
        run("reg", &["add", UNINSTALL_KEY, "/v", name, "/t", kind, "/d", &data, "/f"]);
    }
}

pub fn unregister_uninstall() {
    run("reg", &["delete", UNINSTALL_KEY, "/f"]);
}

pub fn remove_start_menu_entry() {
    let programdata = std::env::var("ProgramData").unwrap_or_else(|_| r"C:\ProgramData".into());
    let _ = std::fs::remove_file(format!(r"{programdata}\Microsoft\Windows\Start Menu\Programs\Pulse.lnk"));
}

/// Removes copies left behind by updates: Program Files\Pulse\pulse.old.exe and
/// pulse-running-*.exe next to this exe (build folder).
pub fn cleanup_leftovers() {
    if let Some(dir) = installed_exe().parent() {
        let _ = std::fs::remove_file(dir.join("pulse.old.exe"));
    }
    if let Some(dir) = std::env::current_exe().ok().and_then(|p| p.parent().map(|d| d.to_path_buf())) {
        if let Ok(rd) = std::fs::read_dir(dir) {
            for e in rd.flatten() {
                let n = e.file_name().to_string_lossy().to_lowercase();
                if n.starts_with("pulse-running-") && n.ends_with(".exe") {
                    let _ = std::fs::remove_file(e.path());
                }
            }
        }
    }
}

// ---------------------------------------------------------------- NitroSense takeover
// NitroSense up to 4 starts two ways: the Predator Service (PSSvc) is started by the firmware
// event the NitroSense key sends, and the "NitroSense" task runs PSLauncher at sign-in.
// NitroSense 5 (Nitro V, 2023 and newer models) has no PSSvc. Its services come as Windows
// drivers: AASSvc ("Acer Agent Service", which hears the key and opens the app) and
// AcerLightingService, both from predatorservice.inf, and ASMSvc from sysmonitorservice.inf,
// AcerSense's twin of it. Its task is "NitroSenseLauncher".
// Switching NitroSense off disables them and closes its processes. All of it is reversible.
// Acer Care Center, Quick Access and the rest of Acer's services are left alone.
fn run(cmd: &str, args: &[&str]) -> String {
    Command::new(cmd)
        .args(args)
        .creation_flags(NO_WINDOW)
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
        .unwrap_or_default()
}

/// Services of Acer's control apps: the Predator Service (PSSvc) that NitroSense and
/// PredatorSense shared, those of version 5, plus any service AcerSense or a later app installs
/// under Program Files\Acer\*Sense*.
fn acer_services() -> Vec<String> {
    let mut out = vec!["PSSvc".to_string()];
    unsafe {
        let mut root = HKEY::default();
        if RegOpenKeyExW(HKEY_LOCAL_MACHINE, w!(r"SYSTEM\CurrentControlSet\Services"), Some(0), KEY_READ, &mut root).is_ok() {
            let mut i = 0;
            loop {
                let mut name = [0u16; 256];
                let mut len = name.len() as u32;
                if RegEnumKeyExW(root, i, Some(windows::core::PWSTR(name.as_mut_ptr())), &mut len, None, None, None, None).is_err() {
                    break;
                }
                i += 1;
                let svc = String::from_utf16_lossy(&name[..len as usize]);
                let mut buf = [0u16; 512];
                let mut blen = (buf.len() * 2) as u32;
                let sub = windows::core::HSTRING::from(svc.as_str());
                if RegGetValueW(root, &sub, w!("ImagePath"), RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ | RRF_NOEXPAND, None, Some(buf.as_mut_ptr() as *mut _), Some(&mut blen)).is_ok() {
                    let path = String::from_utf16_lossy(&buf[..(blen as usize / 2).saturating_sub(1)]).to_lowercase();
                    if is_acer_app_path(&path) && !out.iter().any(|o| o.eq_ignore_ascii_case(&svc)) {
                        out.push(svc);
                    }
                }
            }
            let _ = RegCloseKey(root);
        }
    }
    out.retain(|s| run("sc", &["qc", s]).contains("SERVICE_NAME"));
    out
}

/// Version 5 of Acer's apps: its services sit in Windows' driver store. `path` is lowercase.
fn is_sense5_path(path: &str) -> bool {
    path.contains(r"\predatorservice.inf_") || path.contains(r"\sysmonitorservice.inf_")
}

/// A service binary of NitroSense, PredatorSense or AcerSense (AcerSense lives in
/// Program Files\Acer\XSense on some models). `path` is lowercase.
fn is_acer_app_path(path: &str) -> bool {
    if is_sense5_path(path) {
        return true;
    }
    let vendor = path.contains(r"\acer\") || path.contains("predator") || path.contains("nitro");
    let app = path.contains("sense") || path.contains("pssvc") || path.contains("psagent");
    vendor && app
}

/// Sign-in tasks Acer's apps use to start themselves.
const ACER_TASKS: [&str; 4] = ["NitroSense", "PredatorSense", "AcerSense", "Acer Sense"];
const ACER_PROCESSES: [&str; 8] =
    ["NitroSense.exe", "PredatorSense.exe", "AcerSense.exe", "XSense.exe", "PSLauncher.exe", "PSAgent.exe", "PSAdminAgent.exe", "AcerSenseAgent.exe"];

/// The known task names, plus any other task whose name says NitroSense, PredatorSense
/// or AcerSense (newer versions add their own).
fn acer_task_names() -> Vec<String> {
    let mut names: Vec<String> = ACER_TASKS.iter().map(|t| t.to_string()).collect();
    for line in run("schtasks", &["/Query", "/FO", "CSV", "/NH"]).lines() {
        let Some(name) = line.split(',').next().map(|n| n.trim_matches('"').to_string()) else { continue };
        let l = name.to_lowercase();
        let ours = ["nitrosense", "predatorsense", "acersense", "acer sense", "xsense"].iter().any(|k| l.contains(k));
        let known = names.iter().any(|n| n.eq_ignore_ascii_case(&name) || format!(r"\{n}").eq_ignore_ascii_case(&name));
        if ours && !known {
            names.push(name);
        }
    }
    names
}

pub fn nitrosense_installed() -> bool {
    !acer_services().is_empty() || !acer_tasks().is_empty()
}

/// Every running process of Acer's app: number, file name, and when it started (as FILETIME).
fn sense_processes() -> Vec<(u32, String, u64)> {
    use windows::Win32::Foundation::{CloseHandle, FILETIME};
    use windows::Win32::System::Diagnostics::ToolHelp::*;
    use windows::Win32::System::Threading::*;
    let mut out = Vec::new();
    unsafe {
        let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return out };
        let mut e = PROCESSENTRY32W { dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut more = Process32FirstW(snap, &mut e).is_ok();
        while more {
            let n = e.szExeFile.iter().position(|c| *c == 0).unwrap_or(e.szExeFile.len());
            let name = String::from_utf16_lossy(&e.szExeFile[..n]);
            let pid = e.th32ProcessID;
            let known = ACER_PROCESSES.iter().any(|p| p.eq_ignore_ascii_case(&name));
            // version 5's helpers have everyday names (OpenRGB.exe): only the copies in its own folder
            if known || name.starts_with("Acer") || name.eq_ignore_ascii_case("OpenRGB.exe") {
                if let Ok(p) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) {
                    let mut buf = [0u16; 1024];
                    let mut len = buf.len() as u32;
                    let path = match QueryFullProcessImageNameW(p, PROCESS_NAME_WIN32, windows::core::PWSTR(buf.as_mut_ptr()), &mut len) {
                        Ok(()) => String::from_utf16_lossy(&buf[..len as usize]).to_lowercase(),
                        Err(_) => String::new(),
                    };
                    let (mut start, mut a, mut b, mut c) = (FILETIME::default(), FILETIME::default(), FILETIME::default(), FILETIME::default());
                    let _ = GetProcessTimes(p, &mut start, &mut a, &mut b, &mut c);
                    let _ = CloseHandle(p);
                    if known || is_sense5_path(&path) {
                        out.push((pid, name, (start.dwHighDateTime as u64) << 32 | start.dwLowDateTime as u64));
                    }
                }
            }
            more = Process32NextW(snap, &mut e).is_ok();
        }
        let _ = CloseHandle(snap);
    }
    out
}

/// The NitroSense key was pressed and Pulse has it: if Acer's app opens for the same press
/// after all (a version with yet another way to hear the key), it is closed again, and what
/// starts it is switched off once more. An app that was open before is left alone.
pub fn keep_sense_closed() {
    static WATCHING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    use std::sync::atomic::Ordering::Relaxed;
    if WATCHING.swap(true, Relaxed) {
        return;
    }
    let pressed = unsafe { windows::Win32::System::SystemInformation::GetSystemTimeAsFileTime() };
    let pressed = (pressed.dwHighDateTime as u64) << 32 | pressed.dwLowDateTime as u64;
    std::thread::spawn(move || {
        let mut came = false;
        for _ in 0..16 {
            std::thread::sleep(std::time::Duration::from_millis(250));
            for (pid, name, start) in sense_processes() {
                // FILETIME counts tenths of a microsecond: up to half a second before the press
                if start + 5_000_000 >= pressed {
                    crate::log(&format!("{name} opened with the key: closing it"));
                    run("taskkill", &["/F", "/PID", &pid.to_string()]);
                    came = true;
                }
            }
        }
        if came {
            crate::log(&format!("Acer's services: {}", acer_services().join(", ")));
            disable_nitrosense();
        }
        WATCHING.store(false, Relaxed);
    });
}

pub fn nitrosense_disabled() -> bool {
    let s = acer_services();
    if s.is_empty() {
        // tasks alone: only when it was Pulse that switched them off
        let t = acer_tasks();
        return backup_file().exists() && !t.is_empty() && t.iter().all(|(_, on)| !on);
    }
    !s.is_empty() && s.iter().all(|svc| run("sc", &["qc", svc]).contains("DISABLED"))
}

/// Where the original state of Acer's app is kept until Pulse is uninstalled.
/// True when Pulse switched Acer's app off and saved how it was (uninstalling restores it).
pub fn acer_backup_exists() -> bool {
    backup_file().exists()
}

fn backup_file() -> std::path::PathBuf {
    let pd = std::env::var_os("ProgramData").map(std::path::PathBuf::from).unwrap_or_else(|| r"C:\ProgramData".into());
    pd.join("Pulse").join("acer-app-backup.json")
}

fn acer_tasks() -> Vec<(String, bool)> {
    acer_task_names()
        .iter()
        .filter_map(|t| {
            let out = run("schtasks", &["/Query", "/TN", t, "/FO", "CSV", "/NH"]);
            (!out.trim().is_empty()).then(|| (t.to_string(), !out.contains("Disabled")))
        })
        .collect()
}

/// Whether `list` in the backup has this service or task.
fn recorded(list: &serde_json::Value, name: &str) -> bool {
    list.as_array().into_iter().flatten().any(|v| v["name"].as_str().is_some_and(|n| n.eq_ignore_ascii_case(name)))
}

/// Records how Acer's app was set up, once: services' start types and whether they ran,
/// and which sign-in tasks were on. Something already off when first recorded is taken
/// to be an earlier Pulse's doing, and recorded as Acer's own default (on demand / on).
/// What a newer Pulse finds in addition is added to the record.
fn save_backup() {
    let f = backup_file();
    let old: serde_json::Value = std::fs::read_to_string(&f).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    let services: Vec<serde_json::Value> = acer_services()
        .iter()
        .filter(|svc| !recorded(&old["services"], svc))
        .map(|svc| {
            let qc = run("sc", &["qc", svc]);
            let start = qc
                .lines()
                .find(|l| l.contains("START_TYPE"))
                .and_then(|l| l.split(':').nth(1))
                .and_then(|v| v.split_whitespace().next())
                .and_then(|v| v.parse::<u32>().ok())
                .unwrap_or(3);
            // Pulse up to 1.12.4 only ever switched off PSSvc's kind: others were off before Pulse
            let start = if start == 4 && !is_sense5_path(&qc.to_lowercase()) { 3 } else { start };
            let delayed = qc.contains("(DELAYED)");
            let running = run("sc", &["query", svc]).contains("RUNNING");
            serde_json::json!({ "name": svc, "start": start, "delayed": delayed, "running": running })
        })
        .collect();
    let tasks: Vec<serde_json::Value> =
        acer_tasks().into_iter().filter(|(name, _)| !recorded(&old["tasks"], name)).map(|(name, _on)| serde_json::json!({ "name": name, "enabled": true })).collect();
    if services.is_empty() && tasks.is_empty() && f.exists() {
        return;
    }
    let all = |was: &serde_json::Value, new: Vec<serde_json::Value>| was.as_array().cloned().unwrap_or_default().into_iter().chain(new).collect::<Vec<_>>();
    let all = serde_json::json!({ "services": all(&old["services"], services), "tasks": all(&old["tasks"], tasks) });
    let _ = std::fs::create_dir_all(f.parent().unwrap());
    let _ = std::fs::write(&f, serde_json::to_string_pretty(&all).unwrap());
}

pub fn disable_nitrosense() {
    save_backup();
    for svc in acer_services() {
        run("sc", &["config", &svc, "start=", "disabled"]);
        run("sc", &["stop", &svc]);
    }
    for (t, _) in acer_tasks() {
        run("schtasks", &["/Change", "/TN", &t, "/DISABLE"]);
    }
    for (pid, _, _) in sense_processes() {
        run("taskkill", &["/F", "/PID", &pid.to_string()]);
    }
}

/// Puts Acer's app back as it was before Pulse switched it off (from the backup), or to
/// Acer's defaults when there is no backup.
pub fn restore_nitrosense() {
    let f = backup_file();
    let saved: Option<serde_json::Value> = std::fs::read_to_string(&f).ok().and_then(|t| serde_json::from_str(&t).ok());
    if let Some(b) = saved {
        for svc in b["services"].as_array().into_iter().flatten() {
            let name = svc["name"].as_str().unwrap_or_default();
            if name.is_empty() {
                continue;
            }
            let start = match (svc["start"].as_u64().unwrap_or(3), svc["delayed"].as_bool().unwrap_or(false)) {
                (2, true) => "delayed-auto",
                (2, false) => "auto",
                (4, _) => "disabled",
                _ => "demand",
            };
            run("sc", &["config", name, "start=", start]);
            if svc["running"].as_bool().unwrap_or(false) {
                run("sc", &["start", name]);
            }
        }
        for t in b["tasks"].as_array().into_iter().flatten() {
            if t["enabled"].as_bool().unwrap_or(true) {
                run("schtasks", &["/Change", "/TN", t["name"].as_str().unwrap_or_default(), "/ENABLE"]);
            }
        }
        let _ = std::fs::remove_file(&f);
    } else {
        for svc in acer_services() {
            // version 5's start with Windows; PSSvc is started by the key
            let start = if is_sense5_path(&run("sc", &["qc", &svc]).to_lowercase()) { "auto" } else { "demand" };
            run("sc", &["config", &svc, "start=", start]);
        }
        for (t, _) in acer_tasks() {
            run("schtasks", &["/Change", "/TN", &t, "/ENABLE"]);
        }
    }
}

pub fn remove_program_data() {
    if let Some(d) = backup_file().parent() {
        let _ = std::fs::remove_dir_all(d);
    }
}

const FW_ALLOW: &str = "name=Pulse phone remote";
const FW_PUBLIC: &str = "name=Pulse phone remote, Public networks";

/// Firewall rules for the phone remote, made by the setup so Windows never asks
/// "Allow access?" when the remote is switched on:
/// - allow: the remote's port, for `exe` only, from the local subnet, on Private and Domain
///   networks (a home network);
/// - block: `exe`, on Public networks (cafe, airport Wi-Fi), so the remote stays unreachable
///   there and Windows has an answer instead of asking.
/// Nothing is reachable while the remote is off: Pulse only listens when it is on.
pub fn add_firewall_rules(exe: &std::path::Path) {
    remove_firewall_rule();
    remove_prompt_rules(exe);
    let prog = format!("program={}", exe.display());
    let port = format!("localport={}", crate::remote::PORT);
    let allow = run("netsh", &[
        "advfirewall", "firewall", "add", "rule", FW_ALLOW, "dir=in", "action=allow", "protocol=TCP", &port,
        "remoteip=localsubnet", "profile=private,domain", &prog,
    ]);
    let block = run("netsh", &[
        "advfirewall", "firewall", "add", "rule", FW_PUBLIC, "dir=in", "action=block", "protocol=any", "profile=public", &prog,
    ]);
    crate::log(&format!("firewall rules: allow {}, block public {}", allow.trim(), block.trim()));
}

/// True when both rules exist for `exe` (older installs made only the allow rule, and only
/// with the remote on).
pub fn firewall_rules_present(exe: &std::path::Path) -> bool {
    let exe = exe.display().to_string().to_ascii_lowercase();
    [FW_ALLOW, FW_PUBLIC].iter().all(|r| run("netsh", &["advfirewall", "firewall", "show", "rule", r, "verbose"]).to_ascii_lowercase().contains(&exe))
}

pub fn remove_firewall_rule() {
    run("netsh", &["advfirewall", "firewall", "delete", "rule", FW_ALLOW]);
    run("netsh", &["advfirewall", "firewall", "delete", "rule", FW_PUBLIC]);
}

/// Windows' own rules from an earlier "Allow access?" box for this program, answered or not.
/// The setup's rules replace them.
pub fn remove_prompt_rules(exe: &std::path::Path) {
    let prog = format!("program={}", exe.display());
    run("netsh", &["advfirewall", "firewall", "delete", "rule", "name=pulse", &prog]);
}

/// File name (lower case) of the app whose window is in front, e.g. "valorant.exe".
/// Process id of the window in front.
pub fn foreground_pid() -> u32 {
    unsafe {
        let h = GetForegroundWindow();
        let mut pid = 0u32;
        if !h.is_invalid() {
            GetWindowThreadProcessId(h, Some(&mut pid));
        }
        pid
    }
}

pub fn foreground_exe() -> Option<String> {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::*;
    unsafe {
        let h = GetForegroundWindow();
        if h.is_invalid() {
            return None;
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(h, Some(&mut pid));
        if pid == 0 {
            return None;
        }
        let p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(p, PROCESS_NAME_WIN32, windows::core::PWSTR(buf.as_mut_ptr()), &mut len).is_ok();
        let _ = CloseHandle(p);
        if !ok {
            return None;
        }
        let full = String::from_utf16_lossy(&buf[..len as usize]);
        let path = std::path::PathBuf::from(&full);
        let exe = path.file_name().map(|n| n.to_string_lossy().to_lowercase())?;
        crate::appinfo::remember(&exe, &full);
        Some(exe)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Service paths as seen on real laptops, lower case as `acer_services` compares them.
    #[test]
    fn which_services_are_the_app() {
        for p in [
            r"c:\program files\acer\nitrosense service\pssvc.exe",
            r"c:\program files (x86)\acer\xsense service\acersenseagent.exe",
            // NitroSense 5 (Nitro V, AN16, ...)
            r"\systemroot\system32\driverstore\filerepository\predatorservice.inf_amd64_269fd3cb3a95f72c\acercentralservice.exe",
            r"c:\windows\system32\driverstore\filerepository\predatorservice.inf_amd64_269fd3cb3a95f72c\acerlightingservice.exe",
            r"c:\windows\system32\driverstore\filerepository\sysmonitorservice.inf_amd64_9a721f842c75068a\x64\acersystemcentralservice.exe",
        ] {
            assert!(is_acer_app_path(p), "{p}");
        }
        // Care Center, Quick Access, device info and the store helpers stay on
        for p in [
            r"c:\windows\system32\acerccagent.exe",
            r"c:\windows\system32\acerqaagent.exe",
            r"c:\windows\system32\acerdeviceinfo\acerdeviceinfoagentservice.exe",
            r"c:\windows\system32\driverstore\filerepository\acerservicecomponent.inf_amd64_c9ec0382fd426cdf\acerservicewrapper.exe",
            r"c:\windows\system32\driverstore\filerepository\acerdeviceenablingservicecomponent.inf_amd64_0a9a6f50fc73b215\adesv2svc.exe",
            r"c:\program files\windowsapps\somethingelse\sense.exe",
        ] {
            assert!(!is_acer_app_path(p), "{p}");
        }
    }

    /// Finds NitroSense by its processes; whatever runs here, nothing else may be on the list.
    #[test]
    fn only_acers_app_is_ever_closed() {
        let found = sense_processes();
        println!("Acer's app running here: {found:?}");
        assert!(found.iter().all(|(pid, name, start)| *pid != 0 && *start != 0 && name.to_lowercase().ends_with(".exe")));
        assert!(!found.iter().any(|(pid, ..)| *pid == std::process::id()));
    }

    #[test]
    fn the_backup_grows_but_never_changes() {
        let old = serde_json::json!({ "services": [{ "name": "PSSvc", "start": 3 }], "tasks": [] });
        assert!(recorded(&old["services"], "pssvc") && !recorded(&old["services"], "AASSvc"));
        assert!(!recorded(&old["tasks"], "NitroSense") && !recorded(&serde_json::Value::Null["services"], "PSSvc"));
    }
}
