//! Things Pulse learns by watching the readings over time:
//! - session reports: how hot and loud a game session ran, once it ends
//! - cooling health: whether the laptop runs hotter at full fan speed than it used to (dust)
//! - alerts for the phone: overheating, low battery, a new report, a cooling warning
//! Kept in insights.json next to the settings.

use crate::core::Telemetry;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, VecDeque};
use std::time::{SystemTime, UNIX_EPOCH};

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// A finished session with one app in front.
#[derive(Clone, Debug, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Session {
    pub exe: String,
    /// unix seconds
    pub start: u64,
    pub secs: u32,
    pub cpu_avg: f32,
    pub cpu_peak: f32,
    pub gpu_avg: f32,
    pub gpu_peak: f32,
    pub gpu_load: f32,
    /// seconds with the CPU or GPU at 85°C or more
    pub hot_secs: u32,
    pub rpm_avg: f32,
    pub rpm_peak: u32,
    /// average frame rate and 1 % low, 0 if not measured
    pub fps_avg: f32,
    pub fps_low: f32,
    /// seconds the CPU / GPU slowed itself down because it was too hot (thermal throttling)
    pub cpu_throttle_secs: u32,
    pub gpu_throttle_secs: u32,
    /// how far the clock fell at worst while throttling, % below its normal top speed
    pub cpu_clock_drop: f32,
    pub gpu_clock_drop: f32,
}

#[derive(Default)]
struct Live {
    fps_sum: f32,
    fps_n: u32,
    hist: Vec<u32>,
    exe: String,
    start: u64,
    n: u32,
    away: u32,
    cpu_sum: f32,
    gpu_sum: f32,
    load_sum: f32,
    rpm_sum: f32,
    /// highest clocks seen this session under load while not hot: the chip's normal top speed
    cpu_ref: f32,
    gpu_ref: f32,
    s: Session,
}

/// Throttling: hot, busy, and the clock well below what the chip managed earlier in the session.
const CPU_HOT: f32 = 90.0;
const GPU_HOT: f32 = 84.0;
const SLOWER: f32 = 0.85;

/// One second of throttle detection. `r`: the chip's reference clock (updated here).
fn throttled(temp: f32, load: f32, mhz: f32, hot: f32, r: &mut f32) -> Option<f32> {
    if mhz <= 0.0 || load < 50.0 {
        return None;
    }
    if temp < hot - 8.0 {
        *r = r.max(mhz);
        return None;
    }
    (temp >= hot && *r > 0.0 && mhz < *r * SLOWER).then(|| (1.0 - mhz / *r) * 100.0)
}

/// Readings taken with a fan working hard under heavy load, summed for one day.
#[derive(Clone, Debug, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Day {
    /// days since 1970 (UTC)
    pub day: u32,
    pub cpu_n: u32,
    pub cpu_sum: f32,
    pub gpu_n: u32,
    pub gpu_sum: f32,
    /// seconds Pulse saw the laptop running, and seconds of game sessions
    pub on_secs: u32,
    pub play_secs: u32,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Event {
    pub id: u64,
    pub t: u64,
    /// "hot", "battery", "session", "dust", "week", "boost"
    pub kind: String,
    pub title: String,
    pub body: String,
}

#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Insights {
    pub sessions: VecDeque<Session>,
    pub days: Vec<Day>,
    pub max_cpu_rpm: u32,
    pub max_gpu_rpm: u32,
    pub events: VecDeque<Event>,
    /// cooling warning already raised (cleared once health is good again)
    pub dust_warned: bool,
    /// unix seconds of the last weekly summary alert
    pub last_week_note: u64,
    #[serde(skip)]
    live: Option<Live>,
    #[serde(skip)]
    battery_warned: bool,
    #[serde(skip)]
    ticks: u32,
    #[serde(skip)]
    next_id: u64,
}

/// What the cooling-health check concludes.
pub struct Health {
    /// "learning", "good", "watch", "clean"
    pub state: &'static str,
    /// degrees hotter than at the start (CPU and GPU, whichever is worse)
    pub delta: f32,
    /// days with enough heavy-load readings so far
    pub days: usize,
    pub since_day: u32,
}

const MIN_DAY_SAMPLES: u32 = 300; // 5 minutes of heavy load in a day
const MIN_SESSION_SECS: u32 = 180;

impl Insights {
    pub fn load() -> Self {
        let p = crate::settings::dir().join("insights.json");
        let mut i: Insights = std::fs::read_to_string(p).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
        i.next_id = i.events.iter().map(|e| e.id).max().unwrap_or(0).max(now() * 1000);
        i
    }

    pub fn save(&self) {
        if crate::settings::NO_SAVE.load(std::sync::atomic::Ordering::Relaxed) {
            return;
        }
        let dir = crate::settings::dir();
        let tmp = dir.join("insights.json.tmp");
        if let Ok(s) = serde_json::to_string(self) {
            if std::fs::write(&tmp, s).is_ok() {
                let _ = std::fs::rename(&tmp, dir.join("insights.json"));
            }
        }
    }

    pub fn event(&mut self, kind: &str, title: String, body: String) {
        self.next_id += 1;
        self.events.push_front(Event { id: self.next_id, t: now(), kind: kind.into(), title, body });
        self.events.truncate(30);
    }

    /// One reading (once a second). Returns a session that just ended, if it was worth reporting.
    /// `is_game(exe)`: the app has a game profile.
    pub fn tick(&mut self, t: &Telemetry, fps: Option<&crate::fps::Sample>, is_game: impl Fn(&str) -> bool, fahrenheit: bool, dt: u32) -> Option<Session> {
        let (cpu, gpu) = (t.sensors.cpu_temp, t.sensors.gpu_temp);
        let (cl, gl) = t.stats.map(|s| (s.cpu_load, s.gpu_load)).unwrap_or((0.0, 0.0));
        let deg = |c: f32| if fahrenheit { format!("{:.0}°F", c * 9.0 / 5.0 + 32.0) } else { format!("{c:.0}°") };
        self.ticks += 1;

        // ---- cooling health: temperature with the fan near its top speed under heavy load
        self.max_cpu_rpm = self.max_cpu_rpm.max(t.sensors.cpu_rpm.min(9000));
        self.max_gpu_rpm = self.max_gpu_rpm.max(t.sensors.gpu_rpm.min(9000));
        let today = (now() / 86400) as u32;
        let hard = |rpm: u32, max: u32, load: f32| max >= 3000 && rpm as f32 >= max as f32 * 0.8 && load >= 50.0;
        let cpu_ok = cpu > 0.0 && hard(t.sensors.cpu_rpm, self.max_cpu_rpm, cl);
        let gpu_ok = gpu > 0.0 && hard(t.sensors.gpu_rpm, self.max_gpu_rpm, gl);
        if self.days.last().map(|d| d.day) != Some(today) {
            self.days.push(Day { day: today, ..Default::default() });
            if self.days.len() > 120 {
                self.days.remove(0);
            }
        }
        {
            let d = self.days.last_mut().unwrap();
            d.on_secs += dt;
            if self.live.as_ref().is_some_and(|l| l.exe == t.fg_exe && (is_game(&l.exe) || gl >= 30.0)) {
                d.play_secs += dt;
            }
        }
        if cpu_ok || gpu_ok {
            let d = self.days.last_mut().unwrap();
            if cpu_ok {
                d.cpu_n += 1;
                d.cpu_sum += cpu;
            }
            if gpu_ok {
                d.gpu_n += 1;
                d.gpu_sum += gpu;
            }
        }
        if self.ticks % 300 == 0 {
            self.weekly_note(fahrenheit);
        }
        if self.ticks % 600 == 0 {
            let h = self.health();
            if h.state == "clean" && !self.dust_warned {
                self.dust_warned = true;
                self.event(
                    "dust",
                    "Cooling has got worse".into(),
                    format!("At full fan speed the laptop now runs {:.0}° hotter than it used to. Cleaning the fans and vents usually fixes this.", h.delta),
                );
            } else if h.state == "good" {
                self.dust_warned = false;
            }
            self.save();
        }

        // ---- low battery
        let p = t.power;
        if p.battery_pct >= 0 {
            if p.battery_pct <= 15 && !p.on_ac && !self.battery_warned {
                self.battery_warned = true;
                self.event("battery", format!("Battery at {}%", p.battery_pct), "Plug in the charger soon.".into());
            } else if p.on_ac || p.battery_pct >= 25 {
                self.battery_warned = false;
            }
        }

        // ---- session in progress
        let fg = t.fg_exe.as_str();
        let mut done = None;
        if let Some(l) = &mut self.live {
            if l.exe == fg {
                l.away = 0;
                l.n += 1;
                l.cpu_sum += cpu;
                l.gpu_sum += gpu;
                l.load_sum += gl;
                l.rpm_sum += t.sensors.cpu_rpm.max(t.sensors.gpu_rpm) as f32;
                l.s.cpu_peak = l.s.cpu_peak.max(cpu);
                l.s.gpu_peak = l.s.gpu_peak.max(gpu);
                l.s.rpm_peak = l.s.rpm_peak.max(t.sensors.cpu_rpm.max(t.sensors.gpu_rpm));
                if cpu >= 85.0 || gpu >= 85.0 {
                    l.s.hot_secs += 1;
                }
                if let Some(st) = t.stats {
                    if let Some(d) = throttled(cpu, cl, st.cpu_mhz, CPU_HOT, &mut l.cpu_ref) {
                        l.s.cpu_throttle_secs += 1;
                        l.s.cpu_clock_drop = l.s.cpu_clock_drop.max(d);
                    }
                    if let Some(d) = throttled(gpu, gl, st.gpu_mhz.unwrap_or(0.0), GPU_HOT, &mut l.gpu_ref) {
                        l.s.gpu_throttle_secs += 1;
                        l.s.gpu_clock_drop = l.s.gpu_clock_drop.max(d);
                    }
                }
                if let Some(f) = fps {
                    l.fps_sum += f.fps;
                    l.fps_n += 1;
                    if l.hist.len() != f.hist.len() {
                        l.hist = vec![0; f.hist.len()];
                    }
                    for (a, b) in l.hist.iter_mut().zip(&f.hist) {
                        *a += b;
                    }
                }
            } else {
                // a quick look at another app doesn't end the session
                l.away += 1;
                if l.away > 60 {
                    done = self.live.take();
                }
            }
        }
        let mut report = None;
        if let Some(l) = done {
            let n = l.n.max(1) as f32;
            let s = Session {
                exe: l.exe.clone(),
                start: l.start,
                secs: l.n,
                cpu_avg: l.cpu_sum / n,
                gpu_avg: l.gpu_sum / n,
                gpu_load: l.load_sum / n,
                rpm_avg: l.rpm_sum / n,
                fps_avg: if l.fps_n >= 30 { l.fps_sum / l.fps_n as f32 } else { 0.0 },
                fps_low: if l.fps_n >= 30 { crate::fps::low_1pct(&l.hist).unwrap_or(0.0) } else { 0.0 },
                ..l.s
            };
            // a game: it has a game profile, or it kept the GPU busy
            if s.secs >= MIN_SESSION_SECS && (is_game(&s.exe) || s.gpu_load >= 30.0) {
                let mins = (s.secs + 30) / 60;
                self.event(
                    "session",
                    format!("{} session report", pretty(&s.exe)),
                    format!("{mins} min{}. Peak CPU {}, GPU {}. {}{}",
                        if s.fps_avg > 0.0 { format!(", {:.0} fps", s.fps_avg) } else { String::new() },
                        deg(s.cpu_peak), deg(s.gpu_peak),
                        if s.hot_secs > 0 { format!("{} min above 85°.", (s.hot_secs + 30) / 60) } else { "Never above 85°.".into() },
                        throttle_note(&s)),
                );
                self.sessions.push_front(s.clone());
                self.sessions.truncate(300);
                self.save();
                report = Some(s);
            }
        }
        if self.live.is_none() && !crate::sys::is_shell_exe(fg) && fg != "pulse.exe" {
            self.live = Some(Live { exe: fg.to_string(), start: now(), ..Default::default() });
        }
        report
    }

    /// The last seven days against the seven before.
    pub fn week(&self) -> serde_json::Value {
        let t = now();
        let wk = |from: u64, to: u64| self.sessions.iter().filter(move |s| s.start >= from && s.start < to);
        let this: Vec<&Session> = wk(t.saturating_sub(7 * 86400), u64::MAX).collect();
        let prev_secs: u32 = wk(t.saturating_sub(14 * 86400), t.saturating_sub(7 * 86400)).map(|s| s.secs).sum();
        let secs: u32 = this.iter().map(|s| s.secs).sum();
        let mut per_game: HashMap<&str, u32> = HashMap::new();
        for s in &this {
            *per_game.entry(s.exe.as_str()).or_default() += s.secs;
        }
        let top = per_game.into_iter().max_by_key(|(_, v)| *v);
        let hottest = this.iter().max_by(|a, b| a.cpu_peak.max(a.gpu_peak).partial_cmp(&b.cpu_peak.max(b.gpu_peak)).unwrap());
        let today = (t / 86400) as u32;
        let on: u32 = self.days.iter().filter(|d| d.day + 7 > today).map(|d| d.on_secs).sum();
        let hot_secs: u32 = this.iter().map(|s| s.hot_secs).sum();
        let fps: Vec<f32> = this.iter().filter(|s| s.fps_avg > 0.0).map(|s| s.fps_avg).collect();
        serde_json::json!({
            "play_secs": secs,
            "prev_play_secs": prev_secs,
            "sessions": this.len(),
            "on_secs": on,
            "hot_secs": hot_secs,
            "top": top.map(|(e, v)| serde_json::json!({ "exe": e, "secs": v })),
            "hottest": hottest.map(|s| serde_json::json!({ "exe": s.exe, "peak": s.cpu_peak.max(s.gpu_peak), "start": s.start })),
            "fps_avg": if fps.is_empty() { 0.0 } else { fps.iter().sum::<f32>() / fps.len() as f32 },
        })
    }

    /// Once a week, a short summary as an alert.
    fn weekly_note(&mut self, fahrenheit: bool) {
        let t = now();
        if self.last_week_note == 0 {
            self.last_week_note = t; // start counting from the first run
            return;
        }
        if t < self.last_week_note + 7 * 86400 {
            return;
        }
        self.last_week_note = t;
        let w = self.week();
        let secs = w["play_secs"].as_u64().unwrap_or(0);
        if secs < 600 {
            return;
        }
        let deg = |c: f64| if fahrenheit { format!("{:.0}°F", c * 9.0 / 5.0 + 32.0) } else { format!("{c:.0}°") };
        let hot = w["hottest"].as_object().map(|h| format!(" Hottest: {} at {}.", pretty(h["exe"].as_str().unwrap_or("")), deg(h["peak"].as_f64().unwrap_or(0.0)))).unwrap_or_default();
        self.event("week", "Your week".into(), format!("{:.1} hours of games in {} sessions.{hot}", secs as f64 / 3600.0, w["sessions"]));
        self.save();
    }

    pub fn health(&self) -> Health {
        let good: Vec<&Day> = self.days.iter().filter(|d| d.cpu_n >= MIN_DAY_SAMPLES || d.gpu_n >= MIN_DAY_SAMPLES).collect();
        let since_day = good.first().map(|d| d.day).unwrap_or(0);
        if good.len() < 8 {
            return Health { state: "learning", delta: 0.0, days: good.len(), since_day };
        }
        // first five good days against the last five
        let avg = |ds: &[&Day], cpu: bool| -> Option<f32> {
            let (n, s) = ds.iter().fold((0u32, 0f32), |(n, s), d| if cpu { (n + d.cpu_n, s + d.cpu_sum) } else { (n + d.gpu_n, s + d.gpu_sum) });
            (n >= MIN_DAY_SAMPLES).then(|| s / n as f32)
        };
        let (first, last) = (&good[..5], &good[good.len() - 5..]);
        let mut delta = f32::MIN;
        for cpu in [true, false] {
            if let (Some(a), Some(b)) = (avg(first, cpu), avg(last, cpu)) {
                delta = delta.max(b - a);
            }
        }
        if delta == f32::MIN {
            return Health { state: "learning", delta: 0.0, days: good.len(), since_day };
        }
        let state = if delta >= 7.0 { "clean" } else if delta >= 4.0 { "watch" } else { "good" };
        Health { state, delta, days: good.len(), since_day }
    }
}

/// "valorant.exe" -> "Valorant"
pub fn pretty(exe: &str) -> String {
    let base = exe.strip_suffix(".exe").unwrap_or(exe);
    let mut c = base.chars();
    match c.next() {
        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
        None => String::new(),
    }
}

/// " The CPU slowed down from heat for 4 min (up to 18 % slower)." or "".
pub fn throttle_note(s: &Session) -> String {
    let part = |name: &str, secs: u32, drop: f32| {
        // under 20 s is a blip, not worth a line
        (secs >= 20).then(|| format!("the {name} slowed down from heat for {} (up to {:.0}% slower)", dur(secs), drop))
    };
    let parts: Vec<String> = [part("CPU", s.cpu_throttle_secs, s.cpu_clock_drop), part("GPU", s.gpu_throttle_secs, s.gpu_clock_drop)].into_iter().flatten().collect();
    if parts.is_empty() {
        return String::new();
    }
    let mut t = parts.join(" and ");
    t.replace_range(..1, "T");
    format!(" {t}. Max fans or a cooler room would help.")
}

fn dur(secs: u32) -> String {
    if secs < 90 { format!("{secs} s") } else { format!("{} min", (secs + 30) / 60) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn throttle_detection() {
        let mut r = 0.0;
        // cool and busy: learns the normal top clock
        assert_eq!(throttled(70.0, 90.0, 4200.0, CPU_HOT, &mut r), None);
        assert_eq!(r, 4200.0);
        // hot but still fast: not throttling
        assert_eq!(throttled(93.0, 90.0, 4000.0, CPU_HOT, &mut r), None);
        // hot and much slower: throttling, 25 % down
        let d = throttled(95.0, 90.0, 3150.0, CPU_HOT, &mut r).unwrap();
        assert!((d - 25.0).abs() < 0.1);
        // idle: never counts
        assert_eq!(throttled(95.0, 10.0, 1200.0, CPU_HOT, &mut r), None);
        let s = Session { cpu_throttle_secs: 240, cpu_clock_drop: 25.0, gpu_throttle_secs: 5, ..Default::default() };
        assert_eq!(throttle_note(&s), " The CPU slowed down from heat for 4 min (up to 25% slower). Max fans or a cooler room would help.");
        assert_eq!(throttle_note(&Session::default()), "");
    }
}
