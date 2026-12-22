//! The effect maker's side of the window: the list of the person's own effects, the preview
//! while one is being made, and sharing them as files.

use crate::core::Cmd;
use crate::custom::CustomFx;
use crate::settings::{Effect, NO_SAVE};
use crate::{App, MyFx, S, from_color, keyart, rgb, with_app};
use slint::{ComponentHandle, ModelRc, VecModel};
use std::path::PathBuf;
use std::sync::atomic::Ordering;

/// More than anyone needs, few enough for the list and the settings file
const MOST: usize = 60;
const EXT: &str = "pulsefx";

/// Refreshes the list.
pub fn push(a: &App) {
    let Some(ui) = &a.ui else { return };
    let st = a.settings();
    let list: Vec<MyFx> = st
        .my_effects
        .iter()
        .map(|f| MyFx {
            name: f.name.as_str().into(),
            on: *f == st.lighting.custom,
            colors: ModelRc::new(VecModel::from(f.colors.iter().map(|c| rgb(*c)).collect::<Vec<_>>())),
        })
        .collect();
    ui.global::<S>().set_my_effects(ModelRc::new(VecModel::from(list)));
}

pub fn use_effect(a: &mut App, i: usize) {
    let Some(f) = a.settings().my_effects.get(i).cloned() else { return };
    a.edit(|st| st.lighting.custom = f.clone());
    // the effect may be running already, with another one's colours
    let _ = a.tx.send(Cmd::ApplyGlowCfg);
    crate::set_effect(a, Effect::Custom.index());
    push(a);
}

pub fn delete(a: &mut App, i: usize) {
    a.edit(|st| {
        if i < st.my_effects.len() {
            st.my_effects.remove(i);
        }
    });
    push(a);
}

/// Opens the maker with effect `i`, or a new one.
pub fn open(a: &App, i: i32) {
    let Some(ui) = &a.ui else { return };
    let s = ui.global::<S>();
    let f = a.settings().my_effects.get(i.max(0) as usize).filter(|_| i >= 0).cloned();
    s.set_maker_index(if f.is_some() { i } else { -1 });
    let f = f.unwrap_or(CustomFx { name: String::new(), ..Default::default() });
    s.set_maker_name(f.name.as_str().into());
    s.set_maker_shape(f.shape as i32);
    s.set_maker_direction(f.direction as i32);
    s.set_maker_size(f.size as f32);
    s.set_maker_speed(f.speed as f32);
    s.set_maker_soft(f.soft);
    set_colors(a, f.colors);
    s.set_maker_open(true);
}

fn set_colors(a: &App, c: Vec<[u8; 3]>) {
    if let Some(ui) = &a.ui {
        ui.global::<S>().set_maker_colors(ModelRc::new(VecModel::from(c.into_iter().map(rgb).collect::<Vec<_>>())));
    }
}

/// What the maker shows now.
fn made(a: &App) -> Option<CustomFx> {
    use slint::Model;
    let s = a.ui.as_ref()?.global::<S>();
    let byte = |v: f32| v.round().clamp(0.0, 9.0) as u8;
    Some(
        CustomFx {
            name: s.get_maker_name().to_string(),
            shape: byte(s.get_maker_shape() as f32),
            colors: s.get_maker_colors().iter().map(from_color).collect(),
            direction: byte(s.get_maker_direction() as f32),
            size: byte(s.get_maker_size()),
            speed: byte(s.get_maker_speed()),
            soft: s.get_maker_soft(),
        }
        .tidy(),
    )
}

/// A colour picked for slot `i`; one past the end adds it.
pub fn color(a: &App, i: usize, c: [u8; 3]) {
    let Some(mut f) = made(a) else { return };
    if i < f.colors.len() {
        f.colors[i] = c;
    } else if f.colors.len() < 4 {
        f.colors.push(c);
    }
    set_colors(a, f.colors);
}

pub fn drop_color(a: &App, i: usize) {
    let Some(mut f) = made(a).filter(|f| f.colors.len() > 1 && i < f.colors.len()) else { return };
    f.colors.remove(i);
    set_colors(a, f.colors);
}

/// The preview: every key, or four zones where that is what the keyboard has.
pub fn preview(a: &App) {
    let Some(ui) = &a.ui else { return };
    let s = ui.global::<S>();
    if !s.get_maker_open() {
        return;
    }
    let Some(f) = made(a) else { return };
    let (t, each) = (s.get_t(), crate::extras::key_lights());
    let keys: Vec<_> = keyart::spots()
        .iter()
        .map(|k| if each { f.colour(t, k.x, k.y) } else { f.colour(t, (k.zone as f32 + 0.5) / 4.0, 0.5) })
        .map(|c| rgb(c.map(|v| v.round().clamp(0.0, 255.0) as u8)))
        .collect();
    s.set_maker_keys(ModelRc::new(VecModel::from(keys)));
}

/// A name no other effect has.
fn free_name(have: &[CustomFx], want: &str) -> String {
    let base = if want.is_empty() { "My effect" } else { want };
    let mut name = base.to_string();
    let mut n = 2;
    while have.iter().any(|f| f.name == name) {
        name = format!("{base} {n}");
        n += 1;
    }
    name
}

/// Adds an effect to the list; its place there, or None if the list is full.
fn add(a: &App, f: CustomFx) -> Option<usize> {
    let mut at = None;
    a.edit(|st| {
        if st.my_effects.len() < MOST {
            let name = free_name(&st.my_effects, &f.name);
            st.my_effects.push(CustomFx { name, ..f });
            at = Some(st.my_effects.len() - 1);
        }
    });
    if at.is_none() {
        a.toast("The list is full: remove an effect first");
    }
    at
}

/// "Save and use".
pub fn save(a: &mut App) {
    let Some(f) = made(a) else { return };
    let i = a.ui.as_ref().map_or(-1, |u| u.global::<S>().get_maker_index());
    let at = if i >= 0 && (i as usize) < a.settings().my_effects.len() {
        a.edit(|st| {
            let old = st.my_effects.remove(i as usize);
            let want = if f.name.is_empty() { old.name } else { f.name.clone() };
            let name = free_name(&st.my_effects, &want);
            st.my_effects.insert(i as usize, CustomFx { name, ..f });
        });
        Some(i as usize)
    } else {
        add(a, f)
    };
    let Some(at) = at else { return };
    if let Some(ui) = &a.ui {
        ui.global::<S>().set_maker_open(false);
    }
    use_effect(a, at);
    a.toast(&format!("{} is on your keyboard", a.settings().lighting.custom.name));
}

/// A name that works as a file's on any system.
fn file_name(name: &str) -> String {
    let n: String = name.chars().map(|c| if c.is_alphanumeric() || " -_".contains(c) { c } else { '-' }).collect();
    let n = n.trim();
    format!("{}.{EXT}", if n.is_empty() { "effect" } else { n })
}

/// Saves effect `i` as a file, where the person chooses.
pub fn share(a: &App, i: usize) {
    let Some(f) = a.settings().my_effects.get(i).cloned() else { return };
    std::thread::spawn(move || {
        let done = match dialog::save(&file_name(&f.name)) {
            Ok(None) => return,
            Ok(Some(p)) => std::fs::write(&p, f.to_file()).map(|_| p).map_err(|e| e.to_string()),
            Err(e) => Err(e),
        };
        let _ = slint::invoke_from_event_loop(move || {
            with_app(|a| match done {
                Ok(p) => a.toast(&format!("Saved as {}. Send that file to a friend", p.file_name().unwrap_or_default().to_string_lossy())),
                Err(e) => {
                    crate::log(&format!("sharing an effect: {e}"));
                    a.toast("Couldn't save the file there");
                }
            });
        });
    });
}

fn read(p: &PathBuf) -> Result<CustomFx, String> {
    // an effect is a few hundred bytes; don't swallow a film picked by mistake
    let len = std::fs::metadata(p).map_err(|_| "Couldn't open that file")?.len();
    if len > 64 * 1024 {
        return Err("This isn't a Pulse effect.".into());
    }
    let text = std::fs::read(p).map_err(|_| "Couldn't open that file")?;
    CustomFx::from_file(&String::from_utf8_lossy(&text))
}

/// Adds an effect from a file, and shows it.
pub fn open_file() {
    std::thread::spawn(|| {
        let got = match dialog::open() {
            Ok(None) => return,
            Ok(Some(p)) => read(&p),
            Err(e) => Err(e),
        };
        let _ = slint::invoke_from_event_loop(move || {
            with_app(|a| match got {
                Ok(f) => {
                    if let Some(i) = add(a, f) {
                        use_effect(a, i);
                        a.toast(&format!("Added {}", a.settings().lighting.custom.name));
                    }
                }
                Err(e) => a.toast(&e),
            });
        });
    });
}

/// The night lighting's settings, from the window.
pub fn night_changed(a: &mut App) {
    let Some(ui) = &a.ui else { return };
    let s = ui.global::<S>();
    let (from, to) = (s.get_night_from(), s.get_night_to());
    set_night(a, s.get_night_on(), from, to, s.get_night_look().to_string(), s.get_night_max().round() as i32);
}

pub fn set_night(a: &App, on: bool, from: i32, to: i32, look: String, max: i32) {
    a.edit(|st| {
        st.night_on = on;
        st.night_from = from.rem_euclid(1440) as u16;
        st.night_to = to.rem_euclid(1440) as u16;
        st.night_look = look;
        st.night_max = max.clamp(0, 100) as u8;
    });
    let _ = a.tx.send(Cmd::NightChanged);
}

/// The learning curve's: on or off, and the temperature to stay under.
pub fn learn_changed(a: &mut App, on: bool, target: i32) {
    a.edit(|st| {
        st.learn_on = on;
        st.learn_target = target.clamp(65, 85) as u8;
        let t = st.learn_target as f32;
        crate::learn::keep_safe(&mut st.learn_cpu, t);
        crate::learn::keep_safe(&mut st.learn_gpu, t);
    });
    show_curves(a);
    let _ = a.tx.send(Cmd::ApplyFan);
}

/// Forgets what was learned.
pub fn learn_again(a: &mut App) {
    a.edit(|st| (st.learn_cpu, st.learn_gpu) = (crate::settings::LEARN_START, crate::settings::LEARN_START));
    show_curves(a);
    let _ = a.tx.send(Cmd::ApplyFan);
    a.toast("Learning from the start again");
}

/// Makes the learned curves the person's own, to change by hand.
pub fn learn_keep(a: &mut App) {
    a.edit(|st| {
        (st.curve_cpu, st.curve_gpu) = (st.learn_cpu, st.learn_gpu);
        st.learn_on = false;
    });
    show_curves(a);
    let _ = a.tx.send(Cmd::ApplyFan);
    a.toast("The learned curve is yours now: drag its points as you like");
}

pub fn show_curves(a: &App) {
    let Some(ui) = &a.ui else { return };
    let (s, st) = (ui.global::<S>(), a.settings());
    let (c, g) = st.curves();
    let model = |c: [u8; 5]| ModelRc::new(VecModel::from(c.iter().map(|v| *v as f32).collect::<Vec<_>>()));
    s.set_curve_cpu(model(c));
    s.set_curve_gpu(model(g));
    s.set_learn_on(st.learn_on);
    s.set_learn_target(st.learn_target as i32);
}

/// Follows the learned curves while they are on screen.
pub fn follow_curves(a: &App) {
    if a.settings().learn_on && !NO_SAVE.load(Ordering::Relaxed) {
        show_curves(a);
    }
}

// ---------------------------------------------------------------------- file dialogs
/// The system's own dialogs. Ok(None): the person closed it.
#[cfg(windows)]
mod dialog {
    use std::path::PathBuf;
    use windows::Win32::System::Com::*;
    use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
    use windows::Win32::UI::Shell::*;
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};
    use windows::core::{HSTRING, w};

    const CANCELLED: i32 = 0x8007_04C7_u32 as i32;

    /// Pulse's window, as the button in it was just clicked. Never another program's: a dialog
    /// blocks the window it belongs to.
    fn window() -> Option<HWND> {
        unsafe {
            let w = GetForegroundWindow();
            let mut pid = 0;
            GetWindowThreadProcessId(w, Some(&mut pid));
            (pid == std::process::id()).then_some(w)
        }
    }

    fn show(d: &IFileDialog) -> windows::core::Result<Option<PathBuf>> {
        unsafe {
            let kinds = [COMDLG_FILTERSPEC { pszName: w!("Pulse effect"), pszSpec: w!("*.pulsefx") }];
            d.SetFileTypes(&kinds)?;
            d.SetDefaultExtension(w!("pulsefx"))?;
            match d.Show(window()) {
                Err(e) if e.code().0 == CANCELLED => return Ok(None),
                r => r?,
            }
            let name = d.GetResult()?.GetDisplayName(SIGDN_FILESYSPATH)?;
            let path = PathBuf::from(name.to_hstring().to_os_string());
            CoTaskMemFree(Some(name.0 as _));
            Ok(Some(path))
        }
    }

    fn run(f: impl FnOnce() -> windows::core::Result<Option<PathBuf>>) -> Result<Option<PathBuf>, String> {
        unsafe {
            CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE).ok().map_err(|e| e.to_string())?;
            let r = f().map_err(|e| e.to_string());
            CoUninitialize();
            r
        }
    }

    pub fn save(name: &str) -> Result<Option<PathBuf>, String> {
        run(|| unsafe {
            let d: IFileSaveDialog = CoCreateInstance(&FileSaveDialog, None, CLSCTX_INPROC_SERVER)?;
            d.SetFileName(&HSTRING::from(name))?;
            show(&windows::core::Interface::cast(&d)?)
        })
    }

    pub fn open() -> Result<Option<PathBuf>, String> {
        run(|| unsafe {
            let d: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
            show(&windows::core::Interface::cast(&d)?)
        })
    }
}

/// GNOME's zenity or KDE's kdialog, whichever is there.
#[cfg(not(windows))]
mod dialog {
    use std::path::PathBuf;
    use std::process::Command;

    fn home() -> PathBuf {
        std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default()
    }

    /// None: neither program is installed.
    fn ask(zenity: &[&str], kdialog: &[&str]) -> Option<Option<PathBuf>> {
        for (program, args) in [("zenity", zenity), ("kdialog", kdialog)] {
            if let Ok(out) = Command::new(program).args(args).output() {
                let path = String::from_utf8_lossy(&out.stdout).trim_end_matches('\n').to_string();
                return Some((out.status.success() && !path.is_empty()).then(|| PathBuf::from(path)));
            }
        }
        None
    }

    pub fn save(name: &str) -> Result<Option<PathBuf>, String> {
        let start = home().join(name);
        let at = start.to_string_lossy().to_string();
        let got = ask(
            &["--file-selection", "--save", "--confirm-overwrite", "--title=Share a Pulse effect", &format!("--filename={at}"), "--file-filter=Pulse effect | *.pulsefx"],
            &["--title", "Share a Pulse effect", "--getsavefilename", &at, "*.pulsefx|Pulse effect"],
        );
        // no dialog here: the home folder, without writing over anything
        Ok(match got {
            Some(p) => p,
            None if start.exists() => return Err(format!("{at} is there already")),
            None => Some(start),
        })
    }

    pub fn open() -> Result<Option<PathBuf>, String> {
        let at = format!("{}/", home().to_string_lossy());
        ask(
            &["--file-selection", "--title=Open a Pulse effect", &format!("--filename={at}"), "--file-filter=Pulse effect | *.pulsefx"],
            &["--title", "Open a Pulse effect", "--getopenfilename", &at, "*.pulsefx|Pulse effect"],
        )
        .ok_or_else(|| "Install zenity or kdialog to choose a file".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Opens the real dialogs for a moment, so only when asked for by name. Writes nothing.
    #[cfg(windows)]
    #[test]
    #[ignore]
    fn dialogs() {
        use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
        use windows::Win32::UI::WindowsAndMessaging::*;
        use windows::core::BOOL;
        // presses a button of this process's own dialog once it is there
        unsafe extern "system" fn each(w: HWND, button: LPARAM) -> BOOL {
            unsafe {
                let mut pid = 0;
                GetWindowThreadProcessId(w, Some(&mut pid));
                let mut class = [0u16; 16];
                let n = GetClassNameW(w, &mut class) as usize;
                if pid == std::process::id() && String::from_utf16_lossy(&class[..n]) == "#32770" && IsWindowVisible(w).as_bool() {
                    let _ = PostMessageW(Some(w), WM_COMMAND, WPARAM(button.0 as usize), LPARAM(0));
                }
            }
            BOOL(1)
        }
        let press = |button: isize| {
            std::thread::spawn(move || {
                std::thread::sleep(std::time::Duration::from_millis(2500));
                unsafe { let _ = EnumWindows(Some(each), LPARAM(button)); }
            })
        };
        press(1);
        let p = dialog::save("Pulse dialog test 7731.pulsefx").unwrap().expect("a path");
        assert_eq!(p.file_name().unwrap(), "Pulse dialog test 7731.pulsefx");
        assert!(!p.exists());
        press(2);
        assert_eq!(dialog::open().unwrap(), None);
    }

    #[test]
    fn names() {
        assert_eq!(file_name("Sun/set: 2"), "Sun-set- 2.pulsefx");
        assert_eq!(file_name(" "), "effect.pulsefx");
        let have = [CustomFx { name: "My effect".into(), ..Default::default() }, CustomFx { name: "My effect 2".into(), ..Default::default() }];
        assert_eq!(free_name(&have, ""), "My effect 3");
        assert_eq!(free_name(&have, "Ice"), "Ice");
    }
}
