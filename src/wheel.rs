//! The quick wheel: power mode, fans, lighting, microphone, sound, music and the overlay in a
//! ring over the game. Holding the NitroSense key opens it (hold.rs), or Ctrl+Alt+W.
//!
//! Windows: the game keeps the focus. While the wheel is open the keyboard hook takes the
//! arrows, Enter, Esc and 1 to 8 for it; the mouse works where the game shows a pointer.
//! Linux: the wheel's window takes the focus, as the key helper never holds keys back.

mod draw;

use crate::core::Cmd;
use crate::media::{self, Ask};
use crate::settings::Settings;
use crate::{App, QuickWheel, S, WheelItem, with_app};
use slint::{Color, ComponentHandle, ModelRc, Timer, TimerMode, VecModel};
pub use draw::MID;
use draw::{HUB, IN, OUT};
use std::f32::consts::{PI, TAU};
use std::sync::atomic::{AtomicU8, Ordering::Relaxed};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

/// Closes by itself after this long without a key or the mouse.
const IDLE: Duration = Duration::from_secs(6);
#[derive(Clone, Copy, PartialEq, Debug)]
enum What {
    Power,
    Fans,
    Overlay,
    Sound,
    Music,
    Mic,
    Lights,
    Effect,
}

pub struct Wheel {
    pub ui: QuickWheel,
    items: Vec<What>,
    timer: Timer,
    opened: Instant,
    used: Instant,
    /// the picture as last painted, how it should become, and the timer between the two
    scene: draw::Scene,
    goal: draw::Scene,
    canvas: Option<draw::Canvas>,
    moving: Timer,
    /// the last frame, so a busy computer skips frames instead of moving slower
    stepped: Instant,
    /// the part chosen before, for which way to turn
    was: i32,
}

/// What a key does in the wheel.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Key {
    Left,
    Right,
    Up,
    Down,
    Enter,
    Esc,
    /// 1 to 8, from 0
    Number(u8),
}

impl Key {
    /// Windows key codes, and the same codes from the window on Linux.
    pub fn from_vk(vk: u32) -> Option<Key> {
        Some(match vk {
            0x25 => Key::Left,
            0x27 => Key::Right,
            0x26 => Key::Up,
            0x28 => Key::Down,
            0x0D => Key::Enter,
            0x1B => Key::Esc,
            0x31..=0x38 => Key::Number((vk - 0x31) as u8),
            _ => return None,
        })
    }
}

/// The part under a point of the square: its number, or -1 for the middle, -2 for outside.
fn part_at(x: f32, y: f32, n: usize) -> i32 {
    let (dx, dy) = (x - MID, y - MID);
    let r = dx.hypot(dy);
    if r < (HUB + IN) / 2.0 {
        return -1;
    }
    if r > OUT + 16.0 || n == 0 {
        return -2;
    }
    let step = TAU / n as f32;
    (((dx.atan2(-dy) + step / 2.0).rem_euclid(TAU) / step) as i32).min(n as i32 - 1)
}

/// Asks about the microphone once, so the wheel knows when it first opens.
pub fn prepare() {
    let _ = mic(None);
}

/// The microphone: whether it was muted when last looked at (None: there is none), after muting
/// it or not if asked. Never waits: the sound system can take half a second to answer. A thread
/// of its own looks, also since Windows' sound interfaces and Pulse's windows need the thread
/// they run on set up in ways that exclude each other.
fn mic(mute: Option<bool>) -> Option<bool> {
    // 0 not known yet, 1 heard, 2 muted, 3 no microphone
    static NOW: AtomicU8 = AtomicU8::new(0);
    static ORDERS: OnceLock<Mutex<Sender<Option<bool>>>> = OnceLock::new();
    let orders = ORDERS.get_or_init(|| {
        let (tx, rx) = channel::<Option<bool>>();
        let _ = std::thread::Builder::new().name("mic".into()).spawn(move || {
            while let Ok(first) = rx.recv() {
                // questions that piled up while the sound system was busy need one answer
                let mute = rx.try_iter().fold(first, |a, b| b.or(a));
                if let Some(m) = mute {
                    crate::audio::mute_mic(m);
                }
                NOW.store(crate::audio::mic_muted().map_or(3, |m| 1 + m as u8), Relaxed);
            }
        });
        Mutex::new(tx)
    });
    if let Some(m) = mute {
        NOW.store(1 + m as u8, Relaxed);
    }
    let _ = orders.lock().unwrap().send(mute);
    match NOW.load(Relaxed) {
        3 => None,
        n => Some(n == 2),
    }
}

fn items() -> Vec<What> {
    let m = crate::model::get();
    let lit = m.keyboard != crate::model::Keyboard::None;
    let overlay = cfg!(windows) || crate::overlay_possible();
    [
        (What::Power, !crate::model::modes().is_empty()),
        (What::Fans, m.fan_control),
        (What::Overlay, overlay),
        (What::Sound, true),
        (What::Music, true),
        (What::Mic, mic(None).is_some()),
        (What::Lights, lit),
        (What::Effect, lit),
    ]
    .into_iter()
    .filter(|(_, there)| *there)
    .map(|(w, _)| w)
    .collect()
}

/// Whether the NitroSense key should open the wheel now, not Pulse.
pub fn wanted(a: &App) -> bool {
    // over Pulse's own window the key closes it, as always
    if a.ui.as_ref().is_some_and(crate::is_foreground) {
        return false;
    }
    match a.settings().wheel {
        1 => a.last.rule.is_some() || crate::full_screen(),
        2 => true,
        _ => false,
    }
}

/// Whether holding the key opens the wheel.
pub fn on_hold(a: &App) -> bool {
    #[cfg(target_os = "linux")]
    if !crate::overlay_possible() {
        return false;
    }
    a.settings().wheel != 0
}

pub fn toggle(a: &mut App) {
    if a.wheel.is_some() { close(a) } else { open(a) }
}

pub fn open(a: &mut App) {
    #[cfg(target_os = "linux")]
    if !crate::overlay_possible() {
        return;
    }
    if a.wheel.is_some() {
        return;
    }
    let Some(ui) = crate::new_wheel() else { return };
    ui.global::<S>().set_reduce_motion(!crate::sys::animations_enabled());
    ui.on_part_at(|x, y| with_app(|a| a.wheel.as_ref().map_or(-2, |w| part_at(x, y, w.items.len()))).unwrap_or(-2));
    ui.on_turned(|| {
        with_app(repaint);
    });
    ui.on_moved(|| {
        with_app(|a| a.wheel.as_mut().map(|w| w.used = Instant::now()));
    });
    ui.on_act(|dir| {
        with_app(|a| {
            let i = a.wheel.as_ref().map_or(-1, |w| w.ui.get_at());
            act(a, i, dir)
        });
    });
    ui.on_middle(|| {
        with_app(|a| {
            close(a);
            crate::open_window(a);
        });
    });
    ui.on_leave(|| {
        with_app(close);
    });
    ui.on_key(|vk| {
        if let Some(k) = Key::from_vk(vk as u32) {
            with_app(|a| key(a, k));
        }
    });
    let now = Instant::now();
    a.wheel = Some(Wheel {
        ui,
        items: items(),
        timer: Timer::default(),
        opened: now,
        used: now,
        scene: Default::default(),
        goal: Default::default(),
        canvas: None,
        stepped: now,
        moving: Timer::default(),
        was: 0,
    });
    fill(a);
    let w = a.wheel.as_ref().unwrap();
    // where the mouse is now: it may move on while the wheel opens
    let spot = crate::wheel_spot();
    let _ = w.ui.show();
    for ms in [15u64, 80, 300] {
        let ui = w.ui.as_weak();
        Timer::single_shot(Duration::from_millis(ms), move || {
            if let Some(ui) = ui.upgrade() {
                crate::place_wheel(&ui, spot);
                ui.set_shown(true);
                with_app(repaint);
            }
        });
    }
    w.timer.start(TimerMode::Repeated, Duration::from_millis(250), || {
        with_app(|a| {
            let Some(w) = &a.wheel else { return };
            let gone = cfg!(target_os = "linux") && w.opened.elapsed() > Duration::from_millis(700) && !w.ui.get_focused();
            if gone || w.used.elapsed() > IDLE { close(a) } else { fill(a) }
        });
    });
    crate::keys::wheel_open(true);
    crate::tell_core_visible(a);
}

pub fn close(a: &mut App) {
    crate::keys::wheel_open(false);
    if let Some(w) = a.wheel.take() {
        w.timer.stop();
        w.moving.stop();
        let _ = w.ui.hide();
        drop(w);
        crate::tell_core_visible(a);
        crate::trim_memory();
    }
}

pub fn key(a: &mut App, k: Key) {
    let Some(w) = &mut a.wheel else { return };
    w.used = Instant::now();
    let (n, at) = (w.items.len() as i32, w.ui.get_at());
    let turn = |by: i32| if at < 0 { 0 } else { (at + by).rem_euclid(n) };
    match k {
        Key::Left => w.ui.set_at(turn(-1)),
        Key::Right => w.ui.set_at(turn(1)),
        Key::Up => act(a, at, 1),
        Key::Down => act(a, at, -1),
        Key::Enter => act(a, at, 0),
        Key::Esc => close(a),
        Key::Number(i) if (i as i32) < n => {
            w.ui.set_at(i as i32);
            act(a, i as i32, 0);
        }
        Key::Number(_) => {}
    }
}

/// Changes part `i`. `dir`: 0 a click or Enter, 1 up or forward, -1 down or back.
fn act(a: &mut App, i: i32, dir: i32) {
    let Some(w) = &mut a.wheel else { return };
    w.used = Instant::now();
    let Some(what) = usize::try_from(i).ok().and_then(|i| w.items.get(i).copied()) else { return };
    let st = a.settings();
    let by = if dir == 0 { 1 } else { dir };
    match what {
        What::Power => {
            let next = crate::model::next_mode(st.profile, by);
            crate::set_profile(a, next.index());
            let _ = a.tx.send(Cmd::Flash(next.colour(), 1));
        }
        What::Fans => crate::set_fan(a, (crate::fan_ui(&st) + by).rem_euclid(4)),
        What::Overlay => crate::toggle_overlay(a),
        What::Sound if dir == 0 => media::ask(Ask::Mute(!media::now().muted)),
        What::Sound => media::ask(Ask::Volume((media::now().volume as i32 + dir * 5).clamp(0, 100) as u8)),
        What::Music => media::ask(match dir {
            0 => Ask::PlayPause,
            1 => Ask::Next,
            _ => Ask::Previous,
        }),
        What::Mic => {
            mic(Some(!mic(None).unwrap_or(false)));
        }
        What::Lights if dir == 0 => crate::shortcut(a, crate::keys::Shortcut::Lights),
        What::Lights => crate::step_brightness(a, dir > 0),
        What::Effect => {
            crate::step_effect(a, by);
        }
    }
    fill(a);
    // the sound system answers a moment later
    Timer::single_shot(Duration::from_millis(90), || {
        with_app(|a| fill(a));
    });
}

/// What the wheel shows, from how things are now.
fn fill(a: &mut App) {
    let Some(w) = &a.wheel else { return };
    let (st, m) = (a.settings(), media::now());
    let n = w.items.len();
    let mut parts = Vec::new();
    let list: Vec<WheelItem> = w
        .items
        .iter()
        .enumerate()
        .map(|(i, what)| {
            let (sin, cos) = (i as f32 / n as f32 * TAU).sin_cos();
            let r = (OUT + IN) / 2.0 - 7.0;
            // in the slanted blades of the upper half the words sit beside the middle: outwards
            let aside = 22.0 * sin * cos.max(0.0);
            let (name, value, note, icon, tint, on) = face(*what, a, &st, &m);
            parts.push(draw::Part { tint: rgb(tint), on, level: level(*what, a, &st, &m) });
            WheelItem {
                name: name.into(),
                value: value.into(),
                note: note.into(),
                icon,
                tint,
                on,
                x: MID + r * sin + aside,
                y: MID - r * cos,
            }
        })
        .collect();
    w.ui.set_items(ModelRc::new(VecModel::from(list)));
    let deg = |c: f32| if c <= 0.0 { "--".to_string() } else if st.fahrenheit { format!("{:.0}°", c * 1.8 + 32.0) } else { format!("{c:.0}°") };
    w.ui.set_cpu(deg(a.last.sensors.cpu_temp).into());
    w.ui.set_gpu(deg(a.last.sensors.gpu_temp).into());
    let t = &a.last.sensors;
    let heat = [t.cpu_temp, t.gpu_temp].map(|c| if c <= 0.0 { 0.0 } else { ((c - 35.0) / 65.0).clamp(0.04, 1.0) });
    let mode = rgb(tint_of(st.profile));
    let w = a.wheel.as_mut().unwrap();
    (w.goal.parts, w.goal.heat, w.goal.mode) = (parts, heat, mode);
    repaint(a);
}

fn rgb(c: Color) -> [f32; 3] {
    [c.red(), c.green(), c.blue()].map(|v| v as f32 / 255.0)
}

fn tint_of(p: crate::hw::Profile) -> Color {
    Color::from_argb_encoded([0xFF8b9dff, 0xFF3fd0ff, 0xFFff5a3c, 0xFFff3d8b, 0xFF4be08a][p.index() as usize])
}

/// How far something is turned up, for the bar on its rim.
fn level(what: What, a: &App, st: &Settings, m: &media::Now) -> Option<f32> {
    match what {
        What::Power => {
            let all = crate::model::modes();
            all.iter().position(|p| *p == st.profile).map(|i| (i + 1) as f32 / all.len() as f32)
        }
        What::Fans => Some(a.last.sensors.cpu_rpm.max(a.last.sensors.gpu_rpm) as f32 / 6500.0),
        What::Lights => Some(st.lighting.brightness as f32 / 100.0),
        What::Sound => Some(if m.muted { 0.0 } else { m.volume as f32 / 100.0 }),
        _ => None,
    }
}

/// Moves the picture towards how it should be, a frame at a time, and rests once it is there.
fn repaint(a: &mut App) {
    let Some(w) = &mut a.wheel else { return };
    let (n, at) = (w.items.len(), w.ui.get_at());
    let still = w.ui.global::<S>().get_reduce_motion();
    w.goal.chosen = (0..n).map(|i| (i as i32 == at) as u8 as f32).collect();
    w.goal.hub = (at == -1) as u8 as f32;
    w.goal.open = w.ui.get_shown() as u8 as f32;
    if at != w.was {
        if at >= 0 && w.was >= 0 {
            // the fan in the hub turns the way the choice went
            let by = (at - w.was) as f32 / n as f32 * TAU;
            w.goal.turn += (by + PI).rem_euclid(TAU) - PI;
        }
        w.was = at;
    }
    let scale = w.ui.window().scale_factor();
    if still {
        w.scene.chosen = w.goal.chosen.clone();
        (w.scene.hub, w.scene.open, w.scene.turn, w.scene.heat) = (w.goal.hub, w.goal.open, w.goal.turn, w.goal.heat);
    }
    // a degree more or less isn't worth an animation, nor painting for
    for k in 0..2 {
        let by = (w.goal.heat[k] - w.scene.heat[k]).abs();
        if by < 0.012 {
            w.goal.heat[k] = w.scene.heat[k];
        } else if by < 0.12 && w.scene.open >= 1.0 {
            w.scene.heat[k] = w.goal.heat[k];
        }
    }
    let new = w.canvas.as_ref().is_none_or(|c| c.per() != scale);
    if new {
        w.canvas = Some(draw::Canvas::new(scale));
    }
    if w.moving.running() && !new {
        return; // the next frame has it
    }
    w.stepped = Instant::now() - Duration::from_millis(16);
    frame(w);
    if w.scene != w.goal && !w.moving.running() {
        w.moving.start(TimerMode::Repeated, Duration::from_millis(16), || {
            with_app(|a| {
                let Some(w) = &mut a.wheel else { return };
                frame(w);
                if w.scene == w.goal {
                    w.moving.stop();
                }
            });
        });
    }
}

fn frame(w: &mut Wheel) {
    // in frames of 16 ms
    let steps = (w.stepped.elapsed().as_secs_f32() / 0.016).clamp(0.5, 8.0);
    w.stepped = Instant::now();
    let near = |now: &mut f32, goal: f32, by: f32| {
        *now += (goal - *now) * (1.0 - (1.0 - by).powf(steps));
        if (goal - *now).abs() < 0.01 {
            *now = goal;
        }
    };
    let (s, g) = (&mut w.scene, &w.goal);
    if s.parts != g.parts {
        s.parts = g.parts.clone();
    }
    s.mode = g.mode;
    s.chosen.resize(g.chosen.len(), 0.0);
    for (c, goal) in s.chosen.iter_mut().zip(&g.chosen) {
        near(c, *goal, 0.28);
    }
    near(&mut s.hub, g.hub, 0.28);
    near(&mut s.turn, g.turn, 0.16);
    for k in 0..2 {
        near(&mut s.heat[k], g.heat[k], 0.12);
    }
    // opens at an even pace; the slices ease by themselves
    s.open = if g.open > s.open { (s.open + 0.07 * steps).min(g.open) } else { g.open };
    if let Some(c) = &mut w.canvas {
        w.ui.set_ring(slint::Image::from_rgba8_premultiplied(c.paint(s)));
    }
}

/// Name, how it is, what the up and down keys do, icon, colour and whether it is lit.
fn face(what: What, a: &App, st: &Settings, m: &media::Now) -> (&'static str, String, String, i32, Color, bool) {
    let c = |rgb: u32| Color::from_argb_encoded(0xFF00_0000 | rgb);
    let (ice, red) = (c(0x3fd0ff), c(0xff4d5e));
    match what {
        What::Power => {
            let waits = st.profile.needs_charger() && !a.last.power.on_ac;
            let i = st.profile.index();
            ("Power", st.profile.name().into(), if waits { "when you plug in".into() } else { "↑ ↓ change the mode".into() }, 100 + i, tint_of(st.profile), true)
        }
        What::Fans => {
            let i = crate::fan_ui(st);
            ("Fans", ["Auto", "Max", "Custom", "Curve"][i as usize].into(), "↑ ↓ change the mode".into(), 0, ice, i != 0)
        }
        What::Effect => ("Effect", crate::effect_name(st.lighting.effect).into(), "↑ ↓ change the effect".into(), 1, ice, st.lighting.brightness > 0),
        What::Lights => {
            let b = st.lighting.brightness;
            ("Lights", if b == 0 { "Off".into() } else { format!("{b}%") }, "↑ ↓ brighter, dimmer".into(), 2, c(0xffc24b), b > 0)
        }
        What::Mic => {
            let off = mic(None).unwrap_or(false);
            ("Mic", if off { "Muted" } else { "On" }.into(), if off { "nobody hears you" } else { "Enter mutes it" }.into(), 3 + off as i32, if off { red } else { ice }, true)
        }
        What::Sound => ("Sound", if m.muted { "Muted".into() } else { format!("{}%", m.volume) }, "↑ ↓ louder, quieter".into(), 5 + m.muted as i32, if m.muted { red } else { ice }, true),
        What::Music => {
            let note = if m.has && !m.title.is_empty() { m.title.clone() } else { String::new() };
            ("Music", if !m.has { "Nothing on" } else if m.playing { "Playing" } else { "Paused" }.into(), note, 7 + (m.has && m.playing) as i32, c(0x5ff0b8), m.has && m.playing)
        }
        What::Overlay => ("Overlay", if st.overlay_on { "On" } else { "Off" }.into(), "readings over the game".into(), 9, ice, st.overlay_on),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mouse_finds_the_part_drawn_there() {
        for n in 1..=8usize {
            for i in 0..n {
                let a = i as f32 / n as f32 * TAU;
                let r = (OUT + IN) / 2.0;
                assert_eq!(part_at(MID + r * a.sin(), MID - r * a.cos(), n), i as i32, "part {i} of {n}");
            }
        }
        assert_eq!(part_at(MID, MID, 8), -1);
        assert_eq!(part_at(2.0, 2.0, 8), -2);
        // clockwise from the top: a quarter turn of eight is the third part
        assert_eq!(part_at(MID + 150.0, MID, 8), 2);
    }

    /// The window's thread must stay fit for windows after asking about the microphone.
    #[test]
    #[cfg(windows)]
    fn asking_about_the_microphone_leaves_the_thread_alone() {
        use windows::Win32::System::Ole::{OleInitialize, OleUninitialize};
        std::thread::spawn(|| unsafe {
            let _ = mic(None);
            assert!(OleInitialize(None).is_ok());
            OleUninitialize();
        })
        .join()
        .unwrap();
    }

    #[test]
    fn only_the_wheels_own_keys() {
        assert_eq!(Key::from_vk(0x31), Some(Key::Number(0)));
        assert_eq!(Key::from_vk(0x38), Some(Key::Number(7)));
        // 9, 0, W, A, S, D, Space, Shift, Ctrl and Tab stay with the game
        for vk in [0x39, 0x30, 0x57, 0x41, 0x53, 0x44, 0x20, 0xA0, 0xA2, 0x09] {
            assert_eq!(Key::from_vk(vk), None, "{vk:#x}");
        }
    }
}
