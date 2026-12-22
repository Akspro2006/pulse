//! The small extras of the window: the lock-key pop-up, the charging sounds' settings, the
//! battery's sheet and the effect mixer's choice.

use crate::core::Cmd;
use crate::mixer;
use crate::settings::{Effect, Settings};
use crate::{App, DrainApp, LockPopup, OVERLAY_NEXT, S, battery, keys, sounds, style_overlay, with_app};
use slint::{ComponentHandle, ModelRc, Timer, TimerMode, VecModel};
use std::sync::atomic::Ordering;
use std::time::Duration;

/// How long the lock-key pop-up stays.
const STAY: Duration = Duration::from_millis(2000);

/// Shows "Caps Lock on" for a moment. Another press while it is up changes it in place.
pub fn lock(a: &mut App, which: u8, on: bool) {
    #[cfg(target_os = "linux")]
    if !crate::desktop::x11::there() {
        return;
    }
    let fresh = a.lock.is_none();
    if fresh {
        // the attributes hook runs when the window object is made, so flag it around `new`
        OVERLAY_NEXT.store(true, Ordering::Relaxed);
        let made = LockPopup::new();
        OVERLAY_NEXT.store(false, Ordering::Relaxed);
        let Ok(w) = made else { return };
        w.global::<S>().set_reduce_motion(!crate::sys::animations_enabled());
        a.lock = Some(w);
    }
    let w = a.lock.as_ref().unwrap();
    if fresh || w.get_which() != which as i32 {
        w.set_lit(!on); // as it was: the change is then seen
    }
    w.set_which(which as i32);
    w.set_on(on);
    w.set_down(true);
    let _ = w.show();
    place(w);
    for ms in [15u64, 60, 250] {
        let w = w.as_weak();
        Timer::single_shot(Duration::from_millis(ms), move || {
            if let Some(w) = w.upgrade() {
                place(&w);
                w.set_shown(true);
                if ms == 60 {
                    w.set_lit(on);
                }
                if ms == 250 {
                    w.set_down(false);
                }
            }
        });
    }
    a.lock_timer.start(TimerMode::SingleShot, STAY, || {
        with_app(|a| {
            let Some(w) = &a.lock else { return };
            w.set_shown(false);
            // gone once it has faded
            a.lock_timer.start(TimerMode::SingleShot, Duration::from_millis(220), || {
                with_app(|a| {
                    if let Some(w) = a.lock.take() {
                        let _ = w.hide();
                    }
                });
            });
        });
    });
}

fn place(w: &LockPopup) {
    style_overlay(w.window(), 4, 255);
}

// ---------------------------------------------------------------------- settings
/// Tells the keyboard and sound threads what the settings say.
pub fn apply(st: &Settings) {
    keys::LOCK_POPUP.store(st.lock_popup, Ordering::Relaxed);
    sounds::changed(st);
}

pub fn fill(s: &S, st: &Settings) {
    s.set_lock_popup(st.lock_popup);
    s.set_charge_sounds(st.charge_sounds);
    s.set_charge_in(st.charge_in as i32);
    s.set_charge_out(st.charge_out as i32);
    s.set_charge_volume(st.charge_volume as f32);
    s.set_mix(ModelRc::new(VecModel::from(st.lighting.glow.mix.iter().map(|e| e.index()).collect::<Vec<_>>())));
}

/// From the window. `hear`: play that sound, 1 plugging in, 2 pulling out.
pub fn changed(a: &mut App, hear: i32) {
    let Some(ui) = &a.ui else { return };
    let s = ui.global::<S>();
    let (popup, on, i, o, v) = (s.get_lock_popup(), s.get_charge_sounds(), s.get_charge_in(), s.get_charge_out(), s.get_charge_volume());
    set(a, |st| {
        st.lock_popup = popup;
        st.charge_sounds = on;
        (st.charge_in, st.charge_out) = (sound(i), sound(o));
        st.charge_volume = v.round().clamp(0.0, 100.0) as u8;
    });
    if hear > 0 {
        try_out(a, hear == 1);
    }
}

pub fn sound(i: i32) -> u8 {
    i.clamp(0, sounds::NAMES.len() as i32 - 1) as u8
}

pub fn set(a: &mut App, f: impl FnOnce(&mut Settings)) {
    a.edit(f);
    let st = a.settings();
    apply(&st);
    if let Some(ui) = &a.ui {
        fill(&ui.global::<S>(), &st);
    }
}

pub fn try_out(a: &App, plug: bool) {
    let st = a.settings();
    sounds::try_out(if plug { st.charge_in } else { st.charge_out }, plug, st.charge_volume);
}

// ---------------------------------------------------------------------- the effect mixer
/// Effect number `effect` on quarter `z`.
pub fn mix(a: &mut App, z: i32, effect: i32) {
    let e = Effect::from_index(effect);
    if !(0..4).contains(&z) || !mixer::fits(e) {
        return;
    }
    a.edit(|st| st.lighting.glow.mix[z as usize] = e);
    let _ = a.tx.send(Cmd::ApplyGlowCfg);
    if let Some(ui) = &a.ui {
        fill(&ui.global::<S>(), &a.settings());
    }
}

// ---------------------------------------------------------------------- the battery
/// "2 h 5 min"
fn time(hours: f32) -> String {
    let m = (hours * 60.0).round() as u32;
    if m < 60 { format!("{m} min") } else { format!("{} h {} min", m / 60, m % 60) }
}

/// One plain sentence on how worn it is.
pub fn verdict(health: Option<f32>) -> &'static str {
    match health {
        None => "This battery doesn't report how much it held when new, so its wear can't be worked out.",
        Some(h) if h >= 90.0 => "As good as new.",
        Some(h) if h >= 75.0 => "Normal wear. Nothing to do.",
        Some(h) if h >= 55.0 => "Clearly worn: expect shorter time away from the charger.",
        Some(_) => "Very worn. A new battery would bring the time away from the charger back.",
    }
}

/// What the laptop does with its battery now.
pub fn now_text(s: &battery::State, on_ac: bool, charging: bool) -> String {
    let w = s.cell.and_then(|c| c.watts);
    match (on_ac, w, s.hours) {
        (false, Some(w), Some(h)) => format!("Using {w:.1} W now, about {} left", time(h)),
        (false, Some(w), None) => format!("Using {w:.1} W now"),
        (false, None, Some(h)) => format!("About {} left", time(h)),
        (false, None, None) => "On battery".into(),
        (true, Some(w), _) if charging => format!("Charging at {w:.1} W"),
        (true, ..) => if charging { "Charging".into() } else { "Plugged in".into() },
    }
}

/// Over what the list of apps is.
pub fn span_text(d: &battery::Drain) -> String {
    if d.secs < 60.0 {
        "Nothing yet. Pulse notes this while the laptop runs on its battery.".into()
    } else {
        format!("The last 7 days: {} on battery, {:.1} Wh used", time(d.secs / 3600.0), d.wh)
    }
}

/// Rows of the list: name, exe ("" for the two that aren't apps), share in %, Wh.
pub fn rows(d: &battery::Drain, most: usize) -> Vec<(String, String, f32, f32)> {
    if d.wh <= 0.0 {
        return Vec::new();
    }
    let mut v: Vec<_> = d.apps.iter().take(most).map(|(e, w)| (crate::appinfo::name(e), e.clone(), *w)).collect();
    v.push(("Screen and the laptop itself".into(), String::new(), d.idle_wh));
    v.push((if cfg!(windows) { "Windows" } else { "Linux and the desktop" }.into(), String::new(), d.system_wh));
    v.sort_by(|a, b| b.2.total_cmp(&a.2));
    v.into_iter().map(|(n, e, w)| (n, e, w * 100.0 / d.wh, w)).collect()
}

pub fn push_battery(a: &App) {
    let Some(ui) = &a.ui else { return };
    let s = ui.global::<S>();
    let b = battery::state();
    let c = b.cell.unwrap_or_default();
    s.set_bat_there(b.cell.is_some());
    s.set_bat_health(c.health().unwrap_or(-1.0));
    s.set_bat_verdict(verdict(c.health()).into());
    s.set_bat_design(c.design as f32 / 1000.0);
    s.set_bat_full(c.full as f32 / 1000.0);
    s.set_bat_cycles(c.cycles.map_or(-1, |c| c as i32));
    if !s.get_bat_open() {
        return;
    }
    s.set_bat_now(now_text(&b, a.last.power.on_ac, a.last.power.charging).into());
    s.set_bat_span(span_text(&b.drain).into());
    let apps: Vec<DrainApp> = rows(&b.drain, 6)
        .into_iter()
        .map(|(name, exe, share, wh)| DrainApp { icon: if exe.is_empty() { Default::default() } else { crate::appinfo::slint_icon(&exe) }, app: !exe.is_empty(), name: name.into(), share, wh })
        .collect();
    s.set_bat_apps(ModelRc::new(VecModel::from(apps)));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn battery_words() {
        assert_eq!((time(0.5), time(2.0833)), ("30 min".to_string(), "2 h 5 min".to_string()));
        let mut s = battery::State { cell: Some(battery::Cell { watts: Some(12.34), ..Default::default() }), hours: Some(1.5), ..Default::default() };
        assert_eq!(now_text(&s, false, false), "Using 12.3 W now, about 1 h 30 min left");
        assert_eq!(now_text(&s, true, true), "Charging at 12.3 W");
        s.cell = None;
        assert_eq!(now_text(&s, true, false), "Plugged in");
        assert!(rows(&s.drain, 6).is_empty() && span_text(&s.drain).starts_with("Nothing"));
    }
}
