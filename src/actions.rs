//! Things the phone can ask the laptop to do:
//! - game boost: find apps with open windows using a lot of memory, and close them the
//!   polite way (as if you clicked their close button, so they can ask to save)
//! - lock, sleep, turn the screen off, shut down (with a minute to cancel)

use std::collections::HashMap;
use windows::core::BOOL;
use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM, WPARAM};
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
use windows::Win32::System::Diagnostics::ToolHelp::*;
use windows::Win32::System::ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows::Win32::System::Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_VM_READ};
use windows::Win32::UI::WindowsAndMessaging::*;

#[derive(Clone, Debug, serde::Serialize)]
pub struct Heavy {
    pub exe: String,
    pub mb: u32,
    pub windows: u32,
}

/// Never offered: Windows itself, Pulse, and things that only look like apps.
const NEVER: &[&str] = &[
    "explorer.exe", "pulse.exe", "applicationframehost.exe", "textinputhost.exe", "searchhost.exe", "searchapp.exe",
    "shellexperiencehost.exe", "startmenuexperiencehost.exe", "shellhost.exe", "lockapp.exe", "dwm.exe", "csrss.exe",
    "winlogon.exe", "systemsettings.exe", "taskmgr.exe", "nvidia overlay.exe", "nvidia share.exe", "gamebar.exe",
    "gamebarftserver.exe", "widgets.exe", "phoneexperiencehost.exe", "rundll32.exe",
];

/// Visible, uncloaked top-level windows with a title, by process id.
fn app_windows() -> HashMap<u32, Vec<HWND>> {
    unsafe extern "system" fn each(h: HWND, lp: LPARAM) -> BOOL {
        let out = unsafe { &mut *(lp.0 as *mut HashMap<u32, Vec<HWND>>) };
        unsafe {
            if !IsWindowVisible(h).as_bool() || GetWindow(h, GW_OWNER).is_ok_and(|o| !o.is_invalid()) || GetWindowTextLengthW(h) == 0 {
                return true.into();
            }
            let mut cloaked = 0u32;
            let _ = DwmGetWindowAttribute(h, DWMWA_CLOAKED, &mut cloaked as *mut _ as *mut _, 4);
            if cloaked != 0 {
                return true.into();
            }
            let mut pid = 0u32;
            GetWindowThreadProcessId(h, Some(&mut pid));
            out.entry(pid).or_default().push(h);
        }
        true.into()
    }
    let mut map: HashMap<u32, Vec<HWND>> = HashMap::new();
    unsafe {
        let _ = EnumWindows(Some(each), LPARAM(&mut map as *mut _ as isize));
    }
    map
}

/// Every running process: (pid, exe in lower case).
fn processes() -> Vec<(u32, String)> {
    let mut out = Vec::new();
    unsafe {
        let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return out };
        let mut e = PROCESSENTRY32W { dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        if Process32FirstW(snap, &mut e).is_ok() {
            loop {
                let n = e.szExeFile.iter().position(|c| *c == 0).unwrap_or(e.szExeFile.len());
                out.push((e.th32ProcessID, String::from_utf16_lossy(&e.szExeFile[..n]).to_lowercase()));
                if Process32NextW(snap, &mut e).is_err() {
                    break;
                }
            }
        }
        let _ = CloseHandle(snap);
    }
    out
}

fn memory_mb(pid: u32) -> u32 {
    unsafe {
        let Ok(h) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_VM_READ, false, pid) else { return 0 };
        let mut c = PROCESS_MEMORY_COUNTERS { cb: std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32, ..Default::default() };
        let ok = GetProcessMemoryInfo(h, &mut c, c.cb).is_ok();
        let _ = CloseHandle(h);
        if ok { (c.WorkingSetSize / (1024 * 1024)) as u32 } else { 0 }
    }
}

/// Apps with open windows using 200 MB or more (all their processes together), biggest first.
/// `skip`: the game, apps with game profiles, and apps the person chose to keep.
pub fn heavy_apps(skip: &[String]) -> Vec<Heavy> {
    let wins = app_windows();
    let procs = processes();
    let windowed: std::collections::HashSet<&String> = procs.iter().filter(|(p, _)| wins.contains_key(p)).map(|(_, e)| e).collect();
    let mut by_exe: HashMap<String, Heavy> = HashMap::new();
    for (pid, exe) in &procs {
        if !windowed.contains(exe) || NEVER.contains(&exe.as_str()) || skip.iter().any(|s| s == exe) {
            continue;
        }
        let h = by_exe.entry(exe.clone()).or_insert(Heavy { exe: exe.clone(), mb: 0, windows: 0 });
        h.mb += memory_mb(*pid);
        h.windows += wins.get(pid).map(|w| w.len() as u32).unwrap_or(0);
    }
    let mut v: Vec<Heavy> = by_exe.into_values().filter(|h| h.mb >= 200 && h.windows > 0).collect();
    v.sort_by(|a, b| b.mb.cmp(&a.mb));
    v.truncate(8);
    v
}

/// Asks every window of `exe` to close, as its close button would. Returns how many were asked.
pub fn close_app(exe: &str) -> u32 {
    let pids: Vec<u32> = processes().into_iter().filter(|(_, e)| e == exe).map(|(p, _)| p).collect();
    let mut n = 0;
    for (pid, hs) in app_windows() {
        if pids.contains(&pid) {
            for h in hs {
                unsafe {
                    let _ = PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0));
                }
                n += 1;
            }
        }
    }
    n
}

/// Memory in use, in MB.
pub fn ram_used_mb() -> u64 {
    let mut m = MEMORYSTATUSEX { dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
    unsafe {
        let _ = GlobalMemoryStatusEx(&mut m);
    }
    (m.ullTotalPhys - m.ullAvailPhys) / (1024 * 1024)
}

// ---------------------------------------------------------------- power

fn shutdown_privilege() {
    use windows::Win32::Security::*;
    use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
    unsafe {
        let mut tok = windows::Win32::Foundation::HANDLE::default();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_ADJUST_PRIVILEGES | TOKEN_QUERY, &mut tok).is_err() {
            return;
        }
        let mut luid = windows::Win32::Foundation::LUID::default();
        if LookupPrivilegeValueW(None, SE_SHUTDOWN_NAME, &mut luid).is_ok() {
            let tp = TOKEN_PRIVILEGES { PrivilegeCount: 1, Privileges: [LUID_AND_ATTRIBUTES { Luid: luid, Attributes: SE_PRIVILEGE_ENABLED }] };
            let _ = AdjustTokenPrivileges(tok, false, Some(&tp), 0, None, None);
        }
        let _ = CloseHandle(tok);
    }
}

fn run_hidden(prog: &str, args: &[&str]) -> bool {
    use std::os::windows::process::CommandExt;
    std::process::Command::new(prog).args(args).creation_flags(0x0800_0000).status().map(|s| s.success()).unwrap_or(false)
}

/// "lock", "sleep", "screen_off", "shutdown", "cancel_shutdown". Runs a moment later, so the
/// phone gets its answer first.
pub fn power(what: &str) -> bool {
    let what = what.to_string();
    if !matches!(what.as_str(), "lock" | "sleep" | "screen_off" | "shutdown" | "cancel_shutdown") {
        return false;
    }
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(800));
        match what.as_str() {
            "lock" => unsafe {
                let _ = windows::Win32::System::Shutdown::LockWorkStation();
            },
            "screen_off" => unsafe {
                let _ = PostMessageW(Some(HWND_BROADCAST), WM_SYSCOMMAND, WPARAM(SC_MONITORPOWER as usize), LPARAM(2));
            },
            "sleep" => {
                shutdown_privilege();
                unsafe {
                    let _ = windows::Win32::System::Power::SetSuspendState(false, false, false);
                }
            }
            "shutdown" => {
                run_hidden("shutdown", &["/s", "/t", "60", "/c", "Pulse: shutting down in one minute, as asked from your phone."]);
            }
            _ => {
                run_hidden("shutdown", &["/a"]);
            }
        }
    });
    true
}
