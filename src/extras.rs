//! The controls only some laptops have, between the window (or phone) and the hardware: GPU
//! mode, USB charging while off, the start-up sound, the light bar and logo, the NVIDIA clocks,
//! painting single keys, and teaching the keyboard light keys.
//!
//! Firmware calls can take a while, so they run on a thread of their own and the window shows
//! what the laptop answers, not what was asked for.

use crate::core::Cmd;
use crate::hw::{Profile, gpu_codes};
use crate::{App, S, fill_settings, keys, lights, model, settings, with_app};
use slint::{ComponentHandle, ModelRc, VecModel};
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

/// What the laptop answered last. -1: no such setting here.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Extras {
    /// 0 hybrid, 1 NVIDIA only: what is chosen, and whether it waits for a restart
    pub gpu: i32,
    pub gpu_restart: bool,
    /// battery level USB charging stops at, 0 off
    pub usb: i32,
    pub boot_sound: i32,
    /// an NVIDIA GPU whose clocks Pulse may set
    pub clocks: bool,
}

impl Default for Extras {
    fn default() -> Self {
        Extras { gpu: -1, gpu_restart: false, usb: -1, boot_sound: -1, clocks: false }
    }
}

fn demo() -> bool {
    settings::NO_SAVE.load(Ordering::Relaxed)
}

/// (NVIDIA only, hybrid) numbers for this laptop, and which of the two it started in.
/// Worked out from the screen once per start: after a switch the firmware already gives
/// the new number while the screen still runs as before.
fn gpu_now(saved: ([u8; 2], u64), code: u8) -> Option<((u8, u8), bool, u64)> {
    let boot = crate::gpu::boot_time();
    let nvidia = crate::gpu::nvidia_drives_screen()?;
    let ([only, hybrid], at) = saved;
    if only != 0 && at.abs_diff(boot) < 60 {
        return Some(((only, hybrid), nvidia, boot));
    }
    gpu_codes(code, nvidia).map(|c| (c, nvidia, boot))
}

type AcerRef = std::sync::Arc<std::sync::Mutex<Option<crate::hw::Acer>>>;

fn read(acer: &AcerRef, saved: ([u8; 2], u64), clocks: Option<bool>) -> (Extras, Option<([u8; 2], u64)>) {
    let f = &model::get().features;
    let mut x = Extras { clocks: clocks.unwrap_or_else(crate::gpu::present), ..Default::default() };
    let code = {
        let a = acer.lock().unwrap();
        let Some(a) = a.as_ref() else { return (x, None) };
        if f.usb_charging {
            x.usb = a.usb_charging().map_or(-1, i32::from);
        }
        if f.boot_sound {
            x.boot_sound = a.boot_sound().map_or(-1, i32::from);
        }
        if f.gpu_mode { a.gpu_mode() } else { None }
    };
    let mut keep = None;
    if let Some(code) = code {
        if let Some(((only, hybrid), nvidia, boot)) = gpu_now(saved, code) {
            // "automatic" on some models counts as hybrid
            x.gpu = (code == only) as i32;
            x.gpu_restart = (code == only) != nvidia;
            keep = Some(([only, hybrid], boot));
        }
    }
    (x, keep)
}

/// Asks the laptop, on a thread, and shows the answers.
pub fn refresh(a: &App) {
    if demo() {
        return;
    }
    let st = a.settings();
    let (acer, saved) = (a.sh.acer.clone(), (st.gpu_codes, st.gpu_codes_boot));
    std::thread::spawn(move || {
        let (x, keep) = read(&acer, saved, None);
        let _ = slint::invoke_from_event_loop(move || {
            with_app(|a| shown(a, x, keep));
        });
    });
}

fn shown(a: &mut App, x: Extras, keep: Option<([u8; 2], u64)>) {
    if let Some((codes, boot)) = keep {
        let st = a.settings();
        if st.gpu_codes != codes || st.gpu_codes_boot.abs_diff(boot) >= 60 {
            a.edit(|st| {
                st.gpu_codes = codes;
                st.gpu_codes_boot = boot;
            });
        }
    }
    a.extras = x;
    push(a);
    crate::phone::push(a);
}

/// Runs one firmware change on a thread, then reads everything again and says how it went.
fn change(a: &App, done: String, f: impl FnOnce(&crate::hw::Acer) -> Result<(), String> + Send + 'static) {
    let st = a.settings();
    let (acer, saved, clocks) = (a.sh.acer.clone(), (st.gpu_codes, st.gpu_codes_boot), a.extras.clocks);
    std::thread::spawn(move || {
        let r = acer.lock().unwrap().as_ref().map(f).unwrap_or(Err("the laptop's controls aren't open".into()));
        let (x, keep) = read(&acer, saved, Some(clocks));
        let _ = slint::invoke_from_event_loop(move || {
            with_app(|a| {
                shown(a, x, keep);
                match r {
                    Ok(()) => a.toast(&done),
                    Err(e) => {
                        crate::log(&format!("laptop option: {e}"));
                        a.toast("The laptop didn't take that setting");
                    }
                }
            });
        });
    });
}

pub fn set_gpu_mode(a: &mut App, nvidia_only: bool) {
    if a.extras.gpu < 0 || a.extras.gpu == nvidia_only as i32 {
        push(a);
        return;
    }
    let done = if a.extras.gpu_restart { "GPU mode: back as it was" } else { "Restart the laptop to finish the switch" };
    if demo() {
        a.extras = Extras { gpu: nvidia_only as i32, gpu_restart: !a.extras.gpu_restart, ..a.extras };
        push(a);
        a.toast(done);
        return;
    }
    // the numbers are the ones worked out before any switch in this start of the laptop
    let [only, hybrid] = a.settings().gpu_codes;
    if only == 0 || only == hybrid {
        return;
    }
    let code = if nvidia_only { only } else { hybrid };
    crate::log(&format!("GPU mode: {} (number {code})", if nvidia_only { "NVIDIA only" } else { "hybrid" }));
    change(a, done.into(), move |x| x.set_gpu_mode(code));
}

pub fn set_usb_charging(a: &mut App, level: i32) {
    if a.extras.usb < 0 || ![0, 10, 20, 30].contains(&level) {
        return;
    }
    let done = if level == 0 { "USB charging while off: off".to_string() } else { format!("Charges phones until the battery is at {level}%") };
    if demo() {
        a.extras.usb = level;
        push(a);
        a.toast(&done);
        return;
    }
    change(a, done, move |x| x.set_usb_charging(level as u8));
}

pub fn set_boot_sound(a: &mut App, on: bool) {
    if a.extras.boot_sound < 0 {
        return;
    }
    let done = if on { "Start-up sound on" } else { "Start-up sound off" };
    if demo() {
        a.extras.boot_sound = on as i32;
        push(a);
        a.toast(done);
        return;
    }
    change(a, done.into(), move |x| x.set_boot_sound(on));
}

/// "Pulse knows them", or what to do about it.
fn light_keys_text(st: &settings::Settings) -> &'static str {
    let taught = st.light_keys.iter().filter(|k| **k != 0).count();
    if taught == 2 {
        "Pulse follows the two keys you taught it"
    } else if taught == 1 {
        "Pulse follows the key you taught it"
    } else if keys::knows_light_keys() {
        "Pulse follows this laptop's own keys. Teach them if the brightness here doesn't move along."
    } else {
        "Teach Pulse the two keys, so its brightness moves along with them"
    }
}

/// The window's part of all this.
pub fn push(a: &App) {
    let Some(ui) = &a.ui else { return };
    let (s, st, x) = (ui.global::<S>(), a.settings(), a.extras);
    let have = lights::have();
    s.set_modes(modes());
    s.set_key_lights(key_lights());
    crate::maker::push(a);
    s.set_has_bar(have.bar);
    s.set_has_logo(have.logo);
    s.set_lights_slow(have.slow);
    s.set_gpu_mode(x.gpu);
    s.set_gpu_restart(x.gpu_restart);
    s.set_has_clocks(x.clocks);
    s.set_usb_charging(x.usb);
    s.set_boot_sound(x.boot_sound);
    s.set_has_light_keys(model::get().keyboard != model::Keyboard::None && keys::available());
    s.set_light_keys(light_keys_text(&st).into());
    let (text, bad) = clocks_text(a);
    s.set_clocks_now(text.into());
    s.set_clocks_bad(bad);
}

pub fn modes() -> ModelRc<i32> {
    ModelRc::new(VecModel::from(model::modes().iter().map(|p| p.index()).collect::<Vec<_>>()))
}

/// Every key can have its own colour.
pub fn key_lights() -> bool {
    lights::has_keyboard() || demo() && model::get().keyboard == model::Keyboard::PerKey
}

/// What the clocks are at now, and whether that's bad news.
pub fn clocks_text(a: &App) -> (String, bool) {
    let (st, t) = (a.settings(), &a.last);
    if !t.clocks_error.is_empty() {
        return (format!("Not set: {}", t.clocks_error), true);
    }
    let text = match (t.clocks, st.oc_when) {
        ((0, 0), 0) => "NVIDIA's own clocks".into(),
        ((0, 0), _) if st.oc_core == 0 && st.oc_mem == 0 => "Choose how much to add".into(),
        ((0, 0), _) if !t.power.on_ac => "Waits for the charger".into(),
        ((0, 0), 1) if !t.effective_profile.needs_charger() => "Starts with Performance mode".into(),
        ((0, 0), _) => "Not running yet".into(),
        ((c, m), _) => format!("Running now: core +{c} MHz, memory +{m} MHz"),
    };
    (text, false)
}

pub fn set_clocks(a: &mut App, when: i32, core: i32, mem: i32) {
    let old = a.settings();
    a.edit(|st| {
        st.oc_when = when.clamp(0, 2) as u8;
        st.oc_core = core.clamp(0, crate::gpu::MAX_CORE);
        st.oc_mem = mem.clamp(0, crate::gpu::MAX_MEM);
    });
    let st = a.settings();
    if (old.oc_when, old.oc_core, old.oc_mem) != (st.oc_when, st.oc_core, st.oc_mem) {
        let _ = a.tx.send(Cmd::ApplyClocks);
    }
    push(a);
}

pub fn set_lights(a: &mut App, bar: lights::LightCfg, logo: lights::LightCfg) {
    a.edit(|st| {
        st.bar = bar;
        st.logo = logo;
    });
    if demo() {
        lights::set_extras(bar, logo);
    }
    let _ = a.tx.send(Cmd::ApplyExtras);
}

/// A second Pulse window with made-up readings, on a pretended Predator with every light.
pub fn open_demo() {
    if let Ok(me) = std::env::current_exe() {
        let _ = std::process::Command::new(me).arg("--demo").spawn();
    }
}


// ---------------------------------------------------------------------- painting keys
thread_local! {
    /// this stroke clears keys instead of colouring them
    static CLEARING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// A stroke over the keyboard picture, at a place in key widths. Begun on a key that already
/// has the colour, it clears keys.
pub fn paint(a: &mut App, x: f32, y: f32, begin: bool) {
    let Some(scan) = crate::keymap::picture().iter().find(|k| x >= k.x && x < k.x + k.w && y >= k.y && y < k.y + k.h).map(|k| k.scan).filter(|s| *s != 0) else { return };
    let Some(ui) = &a.ui else { return };
    let col = crate::from_color(ui.global::<S>().get_paint_color());
    let st = a.settings();
    let has = st.lighting.keys.iter().find(|k| k.0 == scan).map(|k| k.1);
    if begin {
        CLEARING.set(has == Some(col));
    }
    let want = (!CLEARING.get()).then_some(col);
    if has == want {
        return;
    }
    a.edit(|st| {
        st.lighting.keys.retain(|k| k.0 != scan);
        if let Some(c) = want {
            st.lighting.keys.push((scan, c));
        }
    });
    painted(a);
}

pub fn paint_clear(a: &mut App) {
    a.edit(|st| st.lighting.keys.clear());
    painted(a);
}

fn painted(a: &mut App) {
    show_painted(a);
    let _ = a.tx.send(Cmd::ApplyLighting);
}

/// Redraws the keyboard picture if the painted keys changed.
pub fn show_painted(a: &App) {
    use slint::Model;
    let st = a.settings();
    let new = crate::key_layout(&st.lighting.keys);
    for (i, k) in new.into_iter().enumerate() {
        if a.keys.row_data(i).as_ref() != Some(&k) {
            a.keys.set_row_data(i, k);
        }
    }
    if let Some(ui) = &a.ui {
        ui.global::<S>().set_painted_keys(st.lighting.keys.len() as i32);
    }
}

/// The per-key keyboard's colours now, in the window's picture. Every other frame is enough.
pub fn show_live(a: &App) {
    use slint::Model;
    thread_local!(static ODD: std::cell::Cell<bool> = const { std::cell::Cell::new(false) });
    let Some(ui) = &a.ui else { return };
    let (s, have) = (ui.global::<S>(), lights::have());
    if ODD.replace(!ODD.get()) {
        return;
    }
    crate::maker::preview(a);
    let effect = s.get_effect();
    if demo() && (key_lights() || have.bar) {
        demo_effect(a, effect);
    }
    if have.bar || have.logo {
        let (bar, logo) = lights::extras_now();
        for (i, c) in bar.unwrap_or_default().into_iter().enumerate() {
            let c = crate::rgb(c);
            if a.live_bar.row_data(i) != Some(c) {
                a.live_bar.set_row_data(i, c);
            }
        }
        s.set_live_logo(crate::rgb(logo.unwrap_or_default()));
    }
    if effect == 0 || !key_lights() {
        return;
    }
    let keys = lights::keys_now();
    // the glow around the keys follows them
    let zones = crate::keyart::quarters(&keys.map(|c| c.map(f32::from)));
    s.set_live_zones(ModelRc::new(VecModel::from(zones.map(|c| crate::rgb(c.map(|v| v as u8))).to_vec())));
    for (i, c) in keys.into_iter().enumerate() {
        let c = crate::rgb(c);
        if a.live_keys.row_data(i) != Some(c) {
            a.live_keys.set_row_data(i, c);
        }
    }
}

/// The demo's made-up readings.
fn demo_live(a: &App) -> crate::fx::Live {
    let t = &a.last;
    let (cl, gl) = t.stats.as_ref().map_or((40.0, 50.0), |s| (s.cpu_load, s.gpu_load));
    crate::fx::Live {
        cpu_t: t.sensors.cpu_temp, gpu_t: t.sensors.gpu_temp, cpu_l: cl, gpu_l: gl, cpu_rpm: 3200.0, gpu_rpm: 3400.0, battery: 72, on_ac: true, charging: true,
        profile: a.settings().profile, app_palette: None,
    }
}

/// The demo has no core, so it runs the shown effect itself, with made-up readings.
fn demo_effect(a: &App, effect: i32) {
    use crate::settings::Effect;
    use std::sync::{Arc, Mutex, atomic::AtomicBool};
    type Running = (i32, Arc<AtomicBool>, Arc<Mutex<crate::glow::Zones>>, Arc<Mutex<settings::GlowCfg>>);
    thread_local!(static RUNNING: std::cell::RefCell<Running> = std::cell::RefCell::new((-1, Arc::default(), Arc::default(), Arc::default())));
    let live = demo_live(a);
    lights::readings(&live);
    RUNNING.with_borrow_mut(|r| {
        // the zones an effect sets reach the light bar and logo through the firmware calls,
        // which the demo hasn't got
        if effect >= 6 {
            for (z, c) in r.2.lock().unwrap().into_iter().enumerate() {
                lights::keyboard_zone(z, c);
            }
        }
        let l = a.settings().lighting;
        let g = l.for_effects();
        if r.0 == effect {
            *r.3.lock().unwrap() = g; // its options may have changed
            return;
        }
        r.1.store(true, Ordering::Relaxed);
        let stop = Arc::new(AtomicBool::new(false));
        let shown = Arc::new(Mutex::new([[0u8; 3]; 4]));
        let cfg = Arc::new(Mutex::new(g));
        *r = (effect, stop.clone(), shown.clone(), cfg.clone());
        if key_lights() {
            lights::pretend_keyboard();
        }
        if effect == 0 {
            lights::keyboard_effect(0, 5, l.brightness, 1, l.color);
            for (z, c) in l.zone_colors.into_iter().enumerate() {
                lights::keyboard_zone(z, c);
            }
            return;
        }
        let e = Effect::ALL[(effect as usize).min(Effect::ALL.len() - 1)];
        if let Some(m) = e.hw_mode() {
            lights::keyboard_effect(m, l.speed, l.brightness, l.direction, l.color);
            return;
        }
        let (acer, paused) = (Arc::default(), Arc::default());
        let (cl, gl, ct, gt) = (live.cpu_l, live.gpu_l, live.cpu_t, live.gpu_t);
        std::thread::spawn(move || match e {
            Effect::ScreenGlow => crate::glow::run(acer, cfg, stop, shown, paused),
            Effect::Audio => crate::audio::run(acer, cfg, stop, shown, paused),
            Effect::Thermal => crate::fx::thermal(acer, cfg, stop, shown, paused, Arc::new(Mutex::new([ct, gt, cl, gl]))),
            Effect::AlbumArt => crate::fx::album(acer, cfg, stop, shown, paused),
            Effect::Mix => crate::mixer::run(acer, cfg, stop, shown, paused, Arc::new(Mutex::new([ct, gt, cl, gl])), Arc::new(Mutex::new(live))),
            _ => crate::fx::run(e, acer, cfg, stop, shown, paused, Arc::new(Mutex::new(live))),
        });
    });
}

// ---------------------------------------------------------------------- the keyboard light keys
/// Waits for a key press: which 0 is the brighter key, 1 the dimmer one.
pub fn teach(a: &mut App, which: u8) {
    keys::LEARN_LIGHT.store(which + 1, Ordering::Relaxed);
    keys::LEARNING.store(true, Ordering::Relaxed);
    let until = Instant::now() + Duration::from_secs(12);
    a.teach_until = Some(until);
    show_teaching(a);
    slint::Timer::single_shot(Duration::from_millis(12_100), move || {
        with_app(|a| {
            if a.teach_until == Some(until) {
                stop_teaching(a);
                a.toast("No key arrived: this one may not reach the system");
            }
        });
    });
}

fn show_teaching(a: &App) {
    if let Some(ui) = &a.ui {
        ui.global::<S>().set_teaching(keys::LEARN_LIGHT.load(Ordering::Relaxed) as i32);
    }
}

/// True if a key was being taught.
pub fn stop_teaching(a: &mut App) -> bool {
    if a.teach_until.take().is_none() {
        return false;
    }
    keys::LEARNING.store(false, Ordering::Relaxed);
    keys::LEARN_LIGHT.store(0, Ordering::Relaxed);
    show_teaching(a);
    push(a);
    true
}

/// The key that was pressed for it. One code can only mean one of the two.
pub fn taught(a: &mut App, brighter: bool, code: u32) {
    let i = !brighter as usize;
    a.edit(|st| {
        if st.light_keys[1 - i] == code {
            st.light_keys[1 - i] = 0;
        }
        st.light_keys[i] = code;
    });
    keys::set_light_keys(a.settings().light_keys);
    stop_teaching(a);
    a.toast(if brighter { "Got it: that key means brighter" } else { "Got it: that key means dimmer" });
}

// ---------------------------------------------------------------------- the Turbo button
/// Predators have a button above the keyboard for Turbo; pressed again, it goes back.
/// Linux: the kernel handles the button itself and Pulse follows the mode.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn turbo_button(a: &mut App) -> bool {
    if !model::get().product.to_uppercase().contains("PREDATOR") || !model::modes().contains(&Profile::Turbo) {
        return false;
    }
    if a.last_turbo.elapsed() < Duration::from_millis(500) {
        return true;
    }
    a.last_turbo = Instant::now();
    let now = a.settings().profile;
    let next = if now == Profile::Turbo {
        a.before_turbo.take().unwrap_or(Profile::Balanced)
    } else {
        a.before_turbo = Some(now);
        Profile::Turbo
    };
    crate::set_profile(a, next.index());
    let _ = a.tx.send(Cmd::Flash(next.colour(), 1));
    true
}

/// Sample answers for the demo.
pub fn pretend(a: &mut App) {
    let f = &model::get().features;
    if f.gpu_mode {
        a.extras = Extras { gpu: 0, gpu_restart: false, usb: 20, boot_sound: 1, clocks: true };
        a.edit(|st| {
            st.oc_when = 1;
            st.oc_core = 100;
            st.oc_mem = 300;
            st.bar.mode = 4;
            st.logo.mode = 4;
            st.logo.effect = 1;
        });
        lights::pretend_on();
        lights::set_extras(a.settings().bar, a.settings().logo);
        a.last.clocks = (100, 300);
    }
    if let Some(ui) = &a.ui {
        fill_settings(ui, &a.settings());
    }
    push(a);
}
