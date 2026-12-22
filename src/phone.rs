//! Glue between the phone remote's web server (remote.rs) and the app: what the phone
//! sees, what it may change, and the pairing sheet in the window. The phone can reach
//! every setting the window has, except painting single keys and teaching the keyboard light keys.

use crate::core::Cmd;
use crate::hw::Profile;
use crate::lights::LightCfg;
use crate::remote;
use crate::settings::{AppRule, Effect, CURVE_T};
use crate::{
    apply_nitrosense, fan_ui, fill_settings, keys, launch_desc, rules_edited, set_effect, set_fan, set_profile, sys,
    toggle_overlay, with_app, App, S,
};
use serde_json::{json, Value};
use slint::{ComponentHandle, Rgba8Pixel, SharedPixelBuffer};
use std::cell::Cell;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

/// The colours offered in the window, in the same order.
const SWATCHES: [[u8; 3]; 9] = [
    [0xff, 0x1f, 0x3d], [0xff, 0x7a, 0x1a], [0xff, 0xd2, 0x1a], [0x2b, 0xd9, 0x4b], [0x19, 0xd3, 0xc5],
    [0x2a, 0x6b, 0xff], [0x8f, 0x45, 0xff], [0xff, 0x3b, 0xc4], [0xff, 0xff, 0xff],
];

fn hex(c: [u8; 3]) -> String {
    format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2])
}

fn parse_hex(s: &str) -> Option<[u8; 3]> {
    let s = s.strip_prefix('#')?;
    if s.len() != 6 {
        return None;
    }
    let v = u32::from_str_radix(s, 16).ok()?;
    Some([(v >> 16) as u8, (v >> 8) as u8, v as u8])
}

thread_local! {
    // asking Windows whether Pulse starts at sign-in runs a program, so ask now and then
    static AUTOSTART: Cell<(bool, Option<Instant>)> = const { Cell::new((false, None)) };
}

fn autostart() -> bool {
    AUTOSTART.with(|c| {
        let (v, at) = c.get();
        if at.is_some_and(|t| t.elapsed() < Duration::from_secs(30)) {
            return v;
        }
        let v = sys::autostart_enabled();
        c.set((v, Some(Instant::now())));
        v
    })
}

fn round1(q: &std::collections::VecDeque<f32>) -> Vec<f32> {
    q.iter().map(|v| (v * 10.0).round() / 10.0).collect()
}

/// What only some laptops have; -1 or null where this one doesn't.
fn laptop_json(a: &App, st: &crate::settings::Settings) -> Value {
    let (x, have) = (a.extras, crate::lights::have());
    let light = |there: bool, l: &LightCfg| if there { json!({ "mode": l.mode, "color": hex(l.color), "brightness": l.brightness, "effect": l.effect, "speed": l.speed }) } else { Value::Null };
    let (now, bad) = crate::extras::clocks_text(a);
    json!({
        "gpu_mode": x.gpu, "gpu_restart": x.gpu_restart, "usb": x.usb, "boot_sound": x.boot_sound,
        "clocks": if x.clocks { json!({ "when": st.oc_when, "core": st.oc_core, "mem": st.oc_mem, "now": now, "bad": bad }) } else { Value::Null },
        "bar": light(have.bar, &st.bar), "logo": light(have.logo, &st.logo),
    })
}

/// The person's own effects, the night lighting and the keys of games.
fn own_json(a: &App, st: &crate::settings::Settings) -> Value {
    json!({
        "fx": st.my_effects.iter().map(|f| json!({ "name": f.name, "colors": f.colors.iter().map(|c| hex(*c)).collect::<Vec<_>>(), "on": *f == st.lighting.custom })).collect::<Vec<_>>(),
        "night": { "on": st.night_on, "from": st.night_from, "to": st.night_to, "look": st.night_look, "max": st.night_max, "now": a.last.night },
        "game_color": hex(st.game_color),
    })
}

/// The battery's wear and what drains it.
fn battery_json(a: &App) -> Value {
    let b = crate::battery::state();
    let Some(c) = b.cell else { return Value::Null };
    json!({
        "health": c.health().map(f32::round), "verdict": crate::popups::verdict(c.health()),
        "full": c.full, "design": c.design, "cycles": c.cycles,
        "now": crate::popups::now_text(&b, a.last.power.on_ac, a.last.power.charging),
        "span": crate::popups::span_text(&b.drain),
        "apps": crate::popups::rows(&b.drain, 6).into_iter().map(|(name, exe, share, wh)| json!({ "name": name, "app": !exe.is_empty(), "share": share.round(), "wh": (wh as f64 * 10.0).round() / 10.0 })).collect::<Vec<_>>(),
    })
}

/// Everything the phone shows, as JSON.
fn state_json(a: &App) -> String {
    let st = a.settings();
    let t = &a.last;
    let stats = t.stats.unwrap_or_default();
    let l = &st.lighting;
    let g = &l.glow;
    let h = a.insights.health();
    let rules: Vec<Value> = st.app_rules.iter().map(|r| json!({ "exe": r.exe, "profile": r.profile, "fan": r.fan, "effect": r.effect, "preset": r.preset, "keys": r.keys })).collect();
    // display names ("VALORANT", not "valorant.exe"); icons come from /api/icon/<exe>
    let app_names: serde_json::Map<String, Value> = st
        .app_rules
        .iter()
        .map(|r| &r.exe)
        .chain(a.recent.iter())
        .map(|e| (e.clone(), Value::from(crate::appinfo::name(e))))
        .collect();
    let m = crate::media::now();
    json!({
        "name": crate::model::get().name,
        "kb": crate::model::get().keyboard.ui(), "key_lights": crate::extras::key_lights(),
        "has_profiles": crate::model::get().profiles,
        "modes": crate::model::modes().iter().map(|p| p.index()).collect::<Vec<_>>(),
        "laptop": laptop_json(a, &st),
        "own": own_json(a, &st),
        "game_keys": st.game_keys,
        "os": std::env::consts::OS,
        "acer_app": crate::model::get().acer_app,
        "fahrenheit": st.fahrenheit,
        "cpu": { "t": t.sensors.cpu_temp, "load": stats.cpu_load, "rpm": t.sensors.cpu_rpm, "mhz": stats.cpu_mhz },
        "gpu": { "t": t.sensors.gpu_temp, "load": stats.gpu_load, "rpm": t.sensors.gpu_rpm, "mhz": stats.gpu_mhz.unwrap_or(-1.0) },
        "sys": t.sensors.sys_temp,
        "ram": [stats.ram_used_gb, stats.ram_total_gb],
        "battery": t.power.battery_pct,
        "charging": t.power.charging,
        "bat": battery_json(a),
        "sounds": crate::sounds::NAMES,
        "on_ac": t.power.on_ac,
        "profile": st.profile.index(),
        "running": t.effective_profile.index(),
        "sync_power": st.sync_windows_power,
        "guard": t.guard_active,
        "fan": {
            "mode": fan_ui(&st), "cpu": st.fan_cpu, "gpu": st.fan_gpu, "guard": st.fan_guard,
            "curve_cpu": st.curves().0, "curve_gpu": st.curves().1, "curve_t": CURVE_T, "learn": st.learn_on, "target": st.learn_target,
        },
        "light": {
            "effect": l.effect.index(), "brightness": l.brightness, "speed": l.speed, "direction": l.direction,
            "color": hex(l.color),
            "zones": l.zone_colors.iter().map(|c| hex(*c)).collect::<Vec<_>>(),
            "zone_on": l.zone_on,
            "live": t.zones.iter().map(|c| hex(*c)).collect::<Vec<_>>(),
            "mix": g.mix.iter().map(|e| e.index()).collect::<Vec<_>>(),
            "recent": l.recent.iter().map(|c| hex(*c)).collect::<Vec<_>>(),
            "glow": { "single": g.single, "reaction": g.reaction, "punch": g.punch, "keep_lit": g.keep_lit, "mirror": g.mirror,
                "audio_style": g.audio_style, "audio_sens": g.audio_sens, "audio_idle": g.audio_idle,
                "thermal_mode": g.thermal_mode, "thermal_lo": g.thermal_lo, "thermal_hi": g.thermal_hi, "thermal_breathe": g.thermal_breathe,
                "meter_src": g.meter_src, "aurora_palette": g.aurora_palette, "fire_load": g.fire_load, "typing_style": g.typing_style },
            "presets": st.presets.iter().map(|p| json!({ "name": p.name, "effect": p.lighting.effect.index(),
                "colors": if p.lighting.effect == Effect::Static { p.lighting.zone_colors.iter().map(|c| hex(*c)).collect::<Vec<_>>() } else { vec![hex(p.lighting.color)] } })).collect::<Vec<_>>(),
        },
        "swatches": SWATCHES.iter().map(|c| hex(*c)).collect::<Vec<_>>(),
        "overlay": st.overlay_on,
        "notify": st.notify_flash,
        "notify_color": hex(st.notify_color),
        "alert": st.alert_on,
        "alert_temp": st.alert_temp,
        "rule": t.rule,
        "rules": rules,
        "recent_apps": a.recent,
        "app_names": app_names,
        "hist": { "cpu": round1(&a.hist.cpu_t), "gpu": round1(&a.hist.gpu_t), "cpu_l": round1(&a.hist.cpu_l), "gpu_l": round1(&a.hist.gpu_l) },
        "sessions": a.insights.sessions,
        "health": { "state": h.state, "delta": h.delta, "days": h.days, "since": h.since_day as u64 * 86400 },
        "events": a.insights.events.iter().take(15).collect::<Vec<_>>(),
        "week": a.insights.week(),
        "fps": a.fps.map(|f| f.round()),
        "fps_low": crate::fps_low(a).map(|f| f.round()),
        "media": { "has": m.has, "playing": m.playing, "title": m.title, "artist": m.artist, "volume": m.volume, "muted": m.muted,
            "palette": m.palette.map(|p| p.iter().map(|c| hex(*c)).collect::<Vec<_>>()) },
        "boost": { "apps": a.boost, "busy": a.boost_scanning, "keep": st.boost_keep },
        "settings": {
            "sticky": sys::sticky_keys_enabled(),
            "win_keys": !st.block_win_keys,
            "backlight_timeout": st.backlight_timeout,
            "autostart": autostart(),
            "replace_nitro": st.replace_nitrosense,
            "nitro_state": a.nitro_state,
            "launch_key": launch_desc(&st),
            "learning": a.learn_until.is_some(),
            "lock_popup": st.lock_popup, "wheel": st.wheel,
            "charge_sounds": st.charge_sounds, "charge_in": st.charge_in, "charge_out": st.charge_out, "charge_volume": st.charge_volume,
        },
    })
    .to_string()
}

/// Hands the phone the latest state and refreshes the pairing sheet's status line.
pub fn push(a: &App) {
    let Some(r) = &a.remote else { return };
    *r.state.lock().unwrap() = state_json(a);
    if let Some(ui) = &a.ui {
        let (txt, linked) = status(r.last_seen.load(Ordering::Relaxed));
        let s = ui.global::<S>();
        s.set_remote_status(txt.into());
        s.set_remote_linked(linked);
    }
}

fn status(last: u64) -> (String, bool) {
    if last == 0 {
        let hint = if cfg!(windows) { "set this Wi-Fi to Private in Windows network settings" } else { "allow Pulse's port in your firewall (docs/linux.md)" };
        return (format!("Waiting for a phone. If it can't connect, {hint}."), false);
    }
    let ago = remote::now().saturating_sub(last);
    match ago {
        0..=4 => ("A phone is connected".into(), true),
        5..=119 => (format!("A phone was here {ago} seconds ago"), false),
        _ => (format!("A phone was here {} minutes ago", ago / 60), false),
    }
}

/// A colour the phone picked: remembered with the recent colours unless it is a preset.
fn remember(a: &App, c: [u8; 3]) {
    if !SWATCHES.contains(&c) {
        a.edit(|st| st.lighting.push_recent(c));
    }
}

/// A change asked for by the phone. One request may carry several.
fn handle(a: &mut App, v: Value) {
    let int = |v: &Value, k: &str| v.get(k).and_then(Value::as_i64).map(|x| x as i32);
    let flag = |v: &Value, k: &str| v.get(k).and_then(Value::as_bool);
    let color = |v: &Value, k: &str| v.get(k).and_then(Value::as_str).and_then(parse_hex);
    let mut lighting = false;

    // ---- power and cooling
    if let Some(i) = int(&v, "profile") {
        set_profile(a, i.clamp(0, Profile::ALL.len() as i32 - 1));
    }
    if let Some(on) = flag(&v, "sync_power") {
        a.edit(|st| st.sync_windows_power = on);
        let _ = a.tx.send(Cmd::ApplyProfile);
    }
    if let Some(i) = int(&v, "fan") {
        set_fan(a, i.clamp(0, 3));
    }
    if let Some(sp) = v.get("fan_speeds").and_then(Value::as_array) {
        let get = |i: usize| sp.get(i).and_then(Value::as_u64).map(|x| x.min(100) as u8);
        if let (Some(c), Some(g)) = (get(0), get(1)) {
            a.edit(|st| {
                st.fan_cpu = c;
                st.fan_gpu = g;
            });
            let _ = a.tx.send(Cmd::ApplyFan);
        }
    }
    if let Some(on) = flag(&v, "fan_guard") {
        a.edit(|st| st.fan_guard = on);
    }
    if v.get("learn").is_some() || v.get("learn_target").is_some() {
        let st = a.settings();
        crate::maker::learn_changed(a, flag(&v, "learn").unwrap_or(st.learn_on), int(&v, "learn_target").unwrap_or(st.learn_target as i32));
    }
    if flag(&v, "learn_again") == Some(true) {
        crate::maker::learn_again(a);
    }
    if flag(&v, "learn_keep") == Some(true) {
        crate::maker::learn_keep(a);
    }
    if let Some(c) = v.get("curve").filter(|_| !a.settings().learn_on) {
        let fan = int(c, "fan").unwrap_or(0);
        if let Some(p) = c.get("points").and_then(Value::as_array).filter(|p| p.len() == 5) {
            let mut pts = [0u8; 5];
            for (i, x) in p.iter().enumerate() {
                pts[i] = x.as_u64().unwrap_or(0).min(100) as u8;
            }
            // a fan curve only ever rises
            for i in 1..5 {
                pts[i] = pts[i].max(pts[i - 1]);
            }
            a.edit(|st| if fan == 0 { st.curve_cpu = pts } else { st.curve_gpu = pts });
            let _ = a.tx.send(Cmd::ApplyFan);
        }
    }

    // ---- what only some laptops have
    if let Some(i) = int(&v, "gpu_mode") {
        crate::extras::set_gpu_mode(a, i == 1);
    }
    if let Some(i) = int(&v, "usb") {
        crate::extras::set_usb_charging(a, i);
    }
    if let Some(on) = flag(&v, "boot_sound") {
        crate::extras::set_boot_sound(a, on);
    }
    if let Some(c) = v.get("clocks").filter(|_| a.extras.clocks) {
        let st = a.settings();
        let (when, core, mem) = (int(c, "when"), int(c, "core"), int(c, "mem"));
        crate::extras::set_clocks(a, when.unwrap_or(st.oc_when as i32), core.unwrap_or(st.oc_core), mem.unwrap_or(st.oc_mem));
    }
    if v.get("bar").is_some() || v.get("logo").is_some() {
        let st = a.settings();
        let read = |k: &str, was: LightCfg| {
            let Some(l) = v.get(k) else { return was };
            LightCfg {
                mode: int(l, "mode").map_or(was.mode, |x| x.clamp(0, 4) as u8),
                color: color(l, "color").unwrap_or(was.color),
                brightness: int(l, "brightness").map_or(was.brightness, |x| x.clamp(0, 100) as u8),
                effect: int(l, "effect").map_or(was.effect, |x| x.clamp(0, crate::barart::Fx::ALL.len() as i32 - 1) as u8),
                speed: int(l, "speed").map_or(was.speed, |x| x.clamp(1, 9) as u8),
            }
        };
        crate::extras::set_lights(a, read("bar", st.bar), read("logo", st.logo));
    }

    // ---- lighting
    if let Some(i) = int(&v, "effect") {
        set_effect(a, i.clamp(0, Effect::ALL.len() as i32 - 1));
    }
    if let Some(m) = v.get("mix") {
        if let (Some(z), Some(e)) = (int(m, "zone"), int(m, "effect")) {
            crate::popups::mix(a, z, e.clamp(0, Effect::ALL.len() as i32 - 1));
        }
    }
    if ["lock_popup", "charge_sounds", "charge_in", "charge_out", "charge_volume"].iter().any(|k| v.get(k).is_some()) {
        crate::popups::set(a, |st| {
            st.lock_popup = flag(&v, "lock_popup").unwrap_or(st.lock_popup);
            st.charge_sounds = flag(&v, "charge_sounds").unwrap_or(st.charge_sounds);
            st.charge_in = int(&v, "charge_in").map_or(st.charge_in, crate::popups::sound);
            st.charge_out = int(&v, "charge_out").map_or(st.charge_out, crate::popups::sound);
            st.charge_volume = int(&v, "charge_volume").map_or(st.charge_volume, |x| x.clamp(0, 100) as u8);
        });
    }
    if let Some(x) = int(&v, "wheel") {
        a.edit(|st| st.wheel = x.clamp(0, 2) as u8);
        if let Some(ui) = &a.ui {
            ui.global::<S>().set_wheel_mode(x.clamp(0, 2));
        }
    }
    if let Some(plug) = flag(&v, "charge_try") {
        crate::popups::try_out(a, plug);
    }
    if flag(&v, "battery_forget") == Some(true) {
        crate::battery::forget();
    }
    if let Some(n) = v.get("my_fx").and_then(Value::as_str) {
        if let Some(i) = a.settings().my_effects.iter().position(|f| f.name == n) {
            crate::maker::use_effect(a, i);
        }
    }
    if let Some(n) = v.get("night") {
        let st = a.settings();
        // a look that exists: the same, the warm glow, or a preset
        let look = n.get("look").and_then(Value::as_str).filter(|l| l.is_empty() || *l == crate::settings::NIGHT_WARM || st.presets.iter().any(|p| p.name == *l));
        crate::maker::set_night(
            a,
            flag(n, "on").unwrap_or(st.night_on),
            int(n, "from").unwrap_or(st.night_from as i32),
            int(n, "to").unwrap_or(st.night_to as i32),
            look.map_or(st.night_look.clone(), str::to_string),
            int(n, "max").unwrap_or(st.night_max as i32),
        );
    }
    if let Some(on) = flag(&v, "game_keys") {
        a.edit(|st| st.game_keys = on);
        lighting = true;
    }
    if let Some(c) = color(&v, "game_color") {
        a.edit(|st| st.game_color = c);
        lighting = true;
    }
    if let Some(b) = int(&v, "brightness") {
        a.edit(|st| st.lighting.brightness = b.clamp(0, 100) as u8);
        lighting = true;
    }
    if let Some(s) = int(&v, "speed") {
        a.edit(|st| st.lighting.speed = s.clamp(1, 9) as u8);
        lighting = true;
    }
    if let Some(d) = int(&v, "direction") {
        a.edit(|st| st.lighting.direction = d.clamp(1, 2) as u8);
        lighting = true;
    }
    if let Some(c) = color(&v, "color") {
        a.edit(|st| st.lighting.color = c);
        remember(a, c);
        lighting = true;
    }
    if let Some(z) = v.get("zone") {
        let i = int(z, "i").unwrap_or(0).clamp(0, 3) as usize;
        if let Some(c) = color(z, "color") {
            a.edit(|st| st.lighting.zone_colors[i] = c);
            remember(a, c);
        }
        if let Some(on) = flag(z, "on") {
            a.edit(|st| st.lighting.zone_on[i] = on);
        }
        lighting = true;
    }
    if let Some(c) = color(&v, "zones_all") {
        a.edit(|st| {
            st.lighting.zone_colors = [c; 4];
            st.lighting.zone_on = [true; 4];
        });
        remember(a, c);
        lighting = true;
    }
    if let Some(g) = v.get("glow") {
        a.edit(|st| {
            let gl = &mut st.lighting.glow;
            if let Some(x) = int(g, "audio_style") { gl.audio_style = x.clamp(0, 2) as u8; }
            if let Some(x) = int(g, "audio_sens") { gl.audio_sens = x.clamp(0, 2) as u8; }
            if let Some(x) = flag(g, "audio_idle") { gl.audio_idle = x; }
            if let Some(x) = int(g, "thermal_mode") { gl.thermal_mode = x.clamp(0, 1) as u8; }
            if let Some(x) = int(g, "thermal_lo") { gl.thermal_lo = x.clamp(30, 80) as u8; }
            if let Some(x) = int(g, "thermal_hi") { gl.thermal_hi = x.clamp(gl.thermal_lo as i32 + 10, 100) as u8; }
            if let Some(x) = flag(g, "thermal_breathe") { gl.thermal_breathe = x; }
            if let Some(x) = int(g, "meter_src") { gl.meter_src = x.clamp(0, 2) as u8; }
            if let Some(x) = int(g, "aurora_palette") { gl.aurora_palette = x.clamp(0, 3) as u8; }
            if let Some(x) = flag(g, "fire_load") { gl.fire_load = x; }
            if let Some(x) = int(g, "typing_style") { gl.typing_style = x.clamp(0, 1) as u8; }
            if let Some(x) = flag(g, "single") { gl.single = x; }
            if let Some(x) = int(g, "reaction") { gl.reaction = x.clamp(0, 2) as u8; }
            if let Some(x) = int(g, "punch") { gl.punch = x.clamp(0, 2) as u8; }
            if let Some(x) = flag(g, "keep_lit") { gl.keep_lit = x; }
            if let Some(x) = flag(g, "mirror") { gl.mirror = x; }
        });
        let _ = a.tx.send(Cmd::ApplyGlowCfg);
    }
    if lighting {
        let _ = a.tx.send(Cmd::ApplyLighting);
    }
    if let Some(n) = v.get("preset_save").and_then(Value::as_str) {
        crate::save_preset(a, n.trim());
    }
    if let Some(n) = v.get("preset_apply").and_then(Value::as_str) {
        crate::apply_preset(a, n);
    }
    if let Some(n) = v.get("preset_delete").and_then(Value::as_str) {
        let n = n.to_string();
        a.edit(|st| st.presets.retain(|p| p.name != n));
        a.edit(|st| st.app_rules.iter_mut().filter(|r| r.preset == n).for_each(|r| r.preset.clear()));
    }

    // ---- media and the laptop itself
    if let Some(m) = v.get("media").and_then(Value::as_str) {
        match m {
            "play_pause" => crate::media::ask(crate::media::Ask::PlayPause),
            "next" => crate::media::ask(crate::media::Ask::Next),
            "previous" => crate::media::ask(crate::media::Ask::Previous),
            _ => {}
        }
    }
    if let Some(x) = int(&v, "volume") {
        crate::media::ask(crate::media::Ask::Volume(x.clamp(0, 100) as u8));
    }
    if let Some(x) = flag(&v, "mute") {
        crate::media::ask(crate::media::Ask::Mute(x));
    }
    if let Some(p) = v.get("power").and_then(Value::as_str) {
        if crate::settings::NO_SAVE.load(Ordering::Relaxed) {
            a.toast(&format!("Demo: the phone asked for {p}"));
        } else if crate::actions::power(p) {
            crate::log(&format!("phone asked: {p}"));
        }
    }
    if flag(&v, "boost_scan") == Some(true) {
        crate::boost_scan(a, false);
    }
    if let Some(e) = v.get("boost_close").and_then(Value::as_str) {
        let list: Vec<String> = if e == "*" { a.boost.iter().map(|h| h.exe.clone()).collect() } else { vec![e.to_string()] };
        // only apps the scan found, never an arbitrary name from the network
        let list = list.into_iter().filter(|x| a.boost.iter().any(|h| &h.exe == x)).collect();
        crate::boost_close(a, list);
    }
    if let Some(e) = v.get("boost_keep").and_then(Value::as_str) {
        if a.boost.iter().any(|h| h.exe == e) {
            crate::boost_keep(a, e);
        }
    }
    if let Some(e) = v.get("boost_unkeep").and_then(Value::as_str) {
        let e = e.to_string();
        a.edit(|st| st.boost_keep.retain(|x| *x != e));
    }

    // ---- while you play
    if let Some(on) = flag(&v, "overlay") {
        if on != a.settings().overlay_on {
            toggle_overlay(a);
        }
    }
    if let Some(on) = flag(&v, "notify") {
        a.edit(|st| st.notify_flash = on);
    }
    if let Some(c) = color(&v, "notify_color") {
        a.edit(|st| st.notify_color = c);
        let _ = a.tx.send(Cmd::Flash(c, 1)); // show the colour once on the keys
    }
    if let Some(on) = flag(&v, "alert") {
        a.edit(|st| st.alert_on = on);
    }
    if let Some(t) = int(&v, "alert_temp") {
        a.edit(|st| st.alert_temp = t.clamp(70, 100) as u8);
    }

    // ---- game profiles
    if let Some(exe) = v.get("rule_add").and_then(Value::as_str) {
        let exe = exe.trim().to_lowercase();
        if exe.len() > (if cfg!(windows) { 4 } else { 0 }) && exe.len() < 80 && (cfg!(not(windows)) || exe.ends_with(".exe")) && !exe.contains(['/', '\\']) {
            a.edit(|st| {
                if !st.app_rules.iter().any(|r| r.exe == exe) {
                    st.app_rules.push(AppRule { exe: exe.clone(), path: crate::appinfo::path_of(&exe).unwrap_or_default(), ..Default::default() });
                }
            });
            rules_edited(a);
        }
    }
    if let Some(i) = int(&v, "rule_remove") {
        a.edit(|st| {
            if (i as usize) < st.app_rules.len() {
                st.app_rules.remove(i as usize);
            }
        });
        rules_edited(a);
    }
    if let Some(r) = v.get("rule_set") {
        let i = int(r, "i").unwrap_or(-1);
        a.edit(|st| {
            let Some(rule) = st.app_rules.get_mut(i.max(0) as usize).filter(|_| i >= 0) else { return };
            if let Some(x) = int(r, "profile") { rule.profile = x.clamp(-1, Profile::ALL.len() as i32 - 1) as i8; }
            if let Some(x) = int(r, "keys") { rule.keys = x.clamp(-1, crate::gamekeys::KINDS.len() as i32) as i8; }
            if let Some(x) = int(r, "fan") { rule.fan = x.clamp(-1, 3) as i8; }
            if let Some(x) = int(r, "effect") { rule.effect = x.clamp(-1, Effect::ALL.len() as i32 - 1) as i8; rule.preset.clear(); }
            if let Some(x) = r.get("preset").and_then(Value::as_str) {
                if x.is_empty() || st.presets.iter().any(|p| p.name == x) {
                    rule.preset = x.to_string();
                }
            }
        });
        rules_edited(a);
    }

    // ---- settings
    if let Some(f) = flag(&v, "fahrenheit") {
        a.edit(|st| st.fahrenheit = f);
    }
    if let Some(on) = flag(&v, "win_keys") {
        a.edit(|st| st.block_win_keys = !on);
        keys::BLOCK_WIN.store(!on, Ordering::Relaxed);
    }
    if let Some(on) = flag(&v, "backlight_timeout") {
        a.edit(|st| st.backlight_timeout = on);
    }
    if let Some(on) = flag(&v, "sticky_keys") {
        sys::set_sticky_keys(on);
        if let Some(ui) = &a.ui {
            ui.global::<S>().set_sticky_keys(on);
        }
    }
    if let Some(on) = flag(&v, "autostart") {
        match sys::set_autostart(on) {
            Ok(()) => {
                AUTOSTART.with(|c| c.set((on, Some(Instant::now()))));
                if let Some(ui) = &a.ui {
                    ui.global::<S>().set_autostart(on);
                }
            }
            Err(e) => crate::log(&format!("autostart: {e}")),
        }
    }
    if let Some(on) = flag(&v, "replace_nitro") {
        a.edit(|st| st.replace_nitrosense = on);
        apply_nitrosense(on);
    }
    if flag(&v, "learn_key") == Some(true) {
        keys::LEARN_LIGHT.store(0, Ordering::Relaxed);
        keys::LEARNING.store(true, Ordering::Relaxed);
        a.learn_until = Some(Instant::now() + Duration::from_secs(20));
        if let Some(ui) = &a.ui {
            ui.global::<S>().set_learning(true);
        }
        a.toast("Press the NitroSense key now");
    }

    a.refresh_tray();
    a.retarget_accent();
    if let Some(ui) = &a.ui {
        fill_settings(ui, &a.settings());
    }
    push(a);
}

/// Starts or stops the server to match the setting, and fills the pairing sheet.
pub fn sync(a: &mut App, demo: bool) {
    let on = a.settings().remote_on;
    if on && a.remote.is_none() {
        if a.settings().remote_key.len() != 32 {
            let k = remote::new_key();
            a.edit(|st| st.remote_key = k);
        }
        let key = a.settings().remote_key;
        // the demo only listens on this computer, so no firewall prompt appears
        let bind = if demo { [127, 0, 0, 1] } else { [0, 0, 0, 0] };
        // rules first: a program that starts listening with none makes Windows ask "Allow access?"
        if !demo {
            firewall();
        }
        match remote::start(bind, key, |v| {
            let _ = slint::invoke_from_event_loop(move || {
                with_app(|a| handle(a, v));
            });
        }) {
            Ok(r) => {
                a.remote = Some(r);
            }
            Err(e) => {
                crate::log(&format!("phone remote: {e}"));
                a.edit(|st| st.remote_on = false);
                a.toast("Phone remote couldn't start: another app uses its network port");
            }
        }
    } else if !on && a.remote.is_some() {
        a.remote = None;
    }
    fill(a);
    push(a);
}

/// Shows the pairing code and address in the window.
pub fn fill(a: &App) {
    let Some(ui) = &a.ui else { return };
    let st = a.settings();
    let s = ui.global::<S>();
    s.set_remote_on(st.remote_on && a.remote.is_some());
    if a.remote.is_none() {
        return;
    }
    let ip = remote::lan_ip().map(|i| i.to_string()).unwrap_or_else(|| "127.0.0.1".into());
    let base = format!("http://{ip}:{}", remote::port());
    s.set_remote_url(base.clone().into());
    s.set_remote_qr(qr_image(&format!("{base}/#k={}", st.remote_key)));
}

/// New pairing key: phones paired before must scan again.
pub fn new_key(a: &mut App, demo: bool) {
    let k = remote::new_key();
    a.edit(|st| st.remote_key = k);
    if a.remote.is_some() {
        a.remote = None;
        sync(a, demo);
    }
    a.toast("New code made. Phones paired before need to scan it");
}

fn qr_image(text: &str) -> slint::Image {
    let Ok(q) = qrcodegen::QrCode::encode_text(text, qrcodegen::QrCodeEcc::Medium) else {
        return slint::Image::default();
    };
    let n = q.size() as u32;
    let mut buf = SharedPixelBuffer::<Rgba8Pixel>::new(n, n);
    let px = buf.make_mut_slice();
    for y in 0..n {
        for x in 0..n {
            let dark = q.get_module(x as i32, y as i32);
            px[(y * n + x) as usize] = if dark { Rgba8Pixel::new(12, 19, 34, 255) } else { Rgba8Pixel::new(255, 255, 255, 255) };
        }
    }
    slint::Image::from_rgba8(buf)
}

/// Makes sure the firewall rules the setup adds are there for this copy of Pulse (an older
/// setup, or a copy run from elsewhere, didn't add them). See sys::add_firewall_rules.
/// Windows Firewall only; on Linux, open the port in the distribution's firewall (docs/linux.md).
#[cfg(not(windows))]
fn firewall() {}

#[cfg(windows)]
fn firewall() {
    let Ok(exe) = std::env::current_exe() else { return };
    if !crate::sys::firewall_rules_present(&exe) {
        crate::sys::add_firewall_rules(&exe);
    }
}
