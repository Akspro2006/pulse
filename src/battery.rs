//! How worn the battery is, and what uses it up. The figures come from the battery itself
//! (battery/win.rs, battery/linux.rs). Which apps drain it is Pulse's own estimate: what the
//! laptop draws beyond its quietest moment is shared out by each program's use of the
//! processor and graphics. Kept for a week in battery.json, on this laptop only.

use crate::settings::{NO_SAVE, dir};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

#[cfg(windows)]
#[path = "battery/win.rs"]
mod os;
#[cfg(target_os = "linux")]
#[path = "battery/linux.rs"]
mod os;

/// The battery's own figures; 0 or None where it doesn't say.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Cell {
    /// milliwatt-hours: when new, full now, left now
    pub design: u32,
    pub full: u32,
    pub left: u32,
    pub cycles: Option<u32>,
    /// what flows out, or in while charging
    pub watts: Option<f32>,
}

impl Cell {
    /// Charge it still holds, in % of when it was new.
    pub fn health(&self) -> Option<f32> {
        // some batteries report nonsense for one of the two; new ones a little over 100
        (self.design >= 5_000 && self.full >= 1_000 && self.full < self.design * 13 / 10).then(|| (self.full as f32 * 100.0 / self.design as f32).min(100.0))
    }
}

/// "" stands for the system's own programs.
pub const SYSTEM: &str = "";

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct Day {
    day: u32,
    /// time on battery, and what was used
    secs: f32,
    wh: f32,
    /// the part of it no program caused: the screen, the board, memory
    idle_wh: f32,
    apps: BTreeMap<String, f32>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct Book {
    /// the least the laptop draws, W
    idle: f32,
    days: Vec<Day>,
}

const KEEP_DAYS: u32 = 7;

impl Book {
    /// Shares out `secs` at `watts` by the programs' `work`.
    fn add(&mut self, today: u32, secs: f32, watts: f32, work: &[(String, f32)]) {
        if !(0.5..400.0).contains(&watts) || secs <= 0.0 {
            return;
        }
        // the quietest moment seen; it creeps back up, as a brighter screen raises it
        self.idle = if self.idle <= 0.0 { watts } else { (self.idle * (1.0 + 0.00002 * secs)).min(watts) };
        self.days.retain(|d| d.day <= today && d.day + KEEP_DAYS > today);
        if self.days.last().is_none_or(|d| d.day != today) {
            self.days.push(Day { day: today, ..Default::default() });
        }
        let d = self.days.last_mut().unwrap();
        d.secs += secs;
        d.wh += watts * secs / 3600.0;
        let all: f32 = work.iter().map(|w| w.1).sum();
        let extra = (watts - self.idle) * secs / 3600.0;
        if all <= 0.0 {
            d.idle_wh += extra + self.idle * secs / 3600.0;
            return;
        }
        d.idle_wh += self.idle * secs / 3600.0;
        for (name, w) in work.iter().filter(|w| w.1 > 0.0) {
            *d.apps.entry(name.clone()).or_default() += extra * w / all;
        }
    }

    fn drain(&self) -> Drain {
        let mut r = Drain::default();
        let mut apps: BTreeMap<&str, f32> = BTreeMap::new();
        for d in &self.days {
            r.secs += d.secs;
            r.wh += d.wh;
            r.idle_wh += d.idle_wh;
            for (n, w) in &d.apps {
                *apps.entry(n).or_default() += w;
            }
        }
        r.system_wh = apps.remove(SYSTEM).unwrap_or(0.0);
        r.apps = apps.into_iter().map(|(n, w)| (n.to_string(), w)).filter(|a| a.1 > r.wh * 0.002).collect();
        r.apps.sort_by(|a, b| b.1.total_cmp(&a.1));
        r.apps.truncate(12);
        r
    }

    fn load() -> Book {
        std::fs::read_to_string(dir().join("battery.json")).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
    }

    fn save(&self) {
        if NO_SAVE.load(Ordering::Relaxed) {
            return;
        }
        let tmp = dir().join("battery.json.tmp");
        if serde_json::to_string(self).is_ok_and(|s| std::fs::write(&tmp, s).is_ok()) {
            let _ = std::fs::rename(&tmp, dir().join("battery.json"));
        }
    }
}

/// The last week on battery.
#[derive(Clone, Debug, Default)]
pub struct Drain {
    pub secs: f32,
    pub wh: f32,
    pub idle_wh: f32,
    pub system_wh: f32,
    /// exe name and Wh, the thirstiest first
    pub apps: Vec<(String, f32)>,
}

#[derive(Clone, Debug, Default)]
pub struct State {
    pub cell: Option<Cell>,
    pub drain: Drain,
    /// hours left at the recent pace, on battery
    pub hours: Option<f32>,
}

static STATE: Mutex<Option<State>> = Mutex::new(None);
static STOP: AtomicBool = AtomicBool::new(false);
static FORGET: AtomicBool = AtomicBool::new(false);

pub fn state() -> State {
    STATE.lock().unwrap().clone().unwrap_or_default()
}

/// Made-up figures, for the demo.
pub fn pretend() {
    let day = Day {
        day: 1,
        secs: 5.4 * 3600.0,
        wh: 71.0,
        idle_wh: 31.5,
        apps: [("chrome.exe", 14.2), ("valorant.exe", 9.6), ("spotify.exe", 3.1), ("discord.exe", 2.8), ("code.exe", 2.2), ("", 7.6)].map(|(n, w)| (n.to_string(), w)).into(),
    };
    let cell = Cell { design: 57_480, full: 48_860, left: 42_500, cycles: Some(214), watts: Some(14.6) };
    *STATE.lock().unwrap() = Some(State { cell: Some(cell), drain: Book { idle: 6.0, days: vec![day] }.drain(), hours: Some(2.9) });
}

/// Forgets which apps drained it.
pub fn forget() {
    FORGET.store(true, Ordering::Relaxed);
    if let Some(s) = STATE.lock().unwrap().as_mut() {
        s.drain = Drain::default();
    }
}

/// Watts from the battery, or worked out from the charge it lost where it doesn't measure them.
#[derive(Default)]
struct Pace {
    from: Option<(Instant, u32)>,
    guess: Option<f32>,
    /// smoothed, for the time left
    even: Option<f32>,
}

impl Pace {
    fn watts(&mut self, c: &Cell, now: Instant) -> Option<f32> {
        if let Some(w) = c.watts.filter(|w| *w > 0.0) {
            return Some(w);
        }
        match self.from {
            Some((t, left)) if left > c.left && now.duration_since(t) >= Duration::from_secs(60) => {
                self.guess = Some((left - c.left) as f32 * 3.6 / now.duration_since(t).as_secs_f32());
                self.from = Some((now, c.left));
            }
            None => self.from = Some((now, c.left)),
            _ => {}
        }
        self.guess
    }

    fn hours(&mut self, w: Option<f32>, left: u32) -> Option<f32> {
        let w = w?;
        let e = self.even.get_or_insert(w);
        *e += (w - *e) * 0.12;
        Some(left as f32 / 1000.0 / e.max(0.5)).filter(|h| *h < 48.0)
    }
}

pub fn start() {
    let _ = std::thread::Builder::new().name("battery".into()).spawn(|| {
        let mut book = Book::load();
        let mut work: Option<os::Work> = None;
        let mut pace = Pace::default();
        let (mut last, mut saved) = (Instant::now(), Instant::now());
        while !STOP.load(Ordering::Relaxed) {
            if FORGET.swap(false, Ordering::Relaxed) {
                book.days.clear();
                book.save();
            }
            let on_ac = crate::stats::power().on_ac;
            let cell = os::cell();
            let now = Instant::now();
            let mut hours = None;
            match cell.filter(|_| !on_ac) {
                Some(c) => {
                    let secs = now.duration_since(last).as_secs_f32();
                    let first = work.is_none();
                    let did = work.get_or_insert_with(os::Work::new).sample();
                    let w = pace.watts(&c, now);
                    // a longer gap: the laptop slept
                    if let Some(w) = w.filter(|_| !first && secs < 60.0) {
                        let today = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| (d.as_secs() / 86400) as u32);
                        book.add(today, secs, w, &did);
                    }
                    hours = pace.hours(w, c.left);
                    if saved.elapsed() > Duration::from_secs(180) {
                        saved = now;
                        book.save();
                    }
                }
                None => {
                    if work.take().is_some() {
                        book.save();
                    }
                    pace = Pace::default();
                }
            }
            last = now;
            let drain = book.drain();
            for (exe, _) in &drain.apps {
                if let Some(p) = work.as_ref().and_then(|w| w.path(exe)) {
                    crate::appinfo::remember(exe, &p);
                }
            }
            *STATE.lock().unwrap() = Some(State { cell, drain, hours });
            for _ in 0..if on_ac { 40 } else { 20 } {
                if STOP.load(Ordering::Relaxed) || crate::stats::power().on_ac != on_ac {
                    break;
                }
                std::thread::sleep(Duration::from_millis(500));
            }
        }
        if work.is_some() {
            book.save();
        }
        STOP.store(false, Ordering::Relaxed);
    });
}

/// Writes down what isn't yet; waits a moment for it.
pub fn stop() {
    STOP.store(true, Ordering::Relaxed);
    for _ in 0..40 {
        if !STOP.load(Ordering::Relaxed) {
            return;
        }
        std::thread::sleep(Duration::from_millis(25));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shares_out_the_drain() {
        let mut b = Book::default();
        let work = |a: f32, s: f32| vec![("game.exe".to_string(), a), (SYSTEM.to_string(), s)];
        b.add(100, 3600.0, 8.0, &[]); // quiet: 8 W is what the laptop itself needs
        b.add(100, 10.0, 8.0, &[]);
        let idle = b.idle;
        assert!((8.0..8.01).contains(&idle), "{idle}");
        b.add(100, 3600.0, 40.0, &work(3.0, 1.0));
        let d = b.drain();
        assert!((d.wh - 48.0).abs() < 0.1, "{d:?}");
        // whatever is shared out adds up to what was used
        assert!((d.idle_wh + d.system_wh + d.apps[0].1 - d.wh).abs() < 0.01, "{d:?}");
        assert!((d.apps[0].1 / d.system_wh - 3.0).abs() < 0.01);
        // a week later the old day is gone; nonsense readings never count
        b.add(107, 10.0, 9000.0, &[]);
        assert_eq!(b.days.len(), 1);
        b.add(107, 10.0, 10.0, &[]);
        assert_eq!((b.days.len(), b.days[0].day), (1, 107));
    }

    #[test]
    fn health_of_odd_batteries() {
        let c = |design, full| Cell { design, full, ..Default::default() }.health();
        assert_eq!(c(50_000, 40_000), Some(80.0));
        assert_eq!(c(50_000, 51_000), Some(100.0));
        assert_eq!((c(0, 40_000), c(50_000, 0), c(50_000, 90_000)), (None, None, None));
    }

    #[test]
    fn pace_without_a_meter() {
        let (mut p, t) = (Pace::default(), Instant::now());
        let c = |left| Cell { left, ..Default::default() };
        assert_eq!(p.watts(&c(50_000), t), None);
        assert_eq!(p.watts(&c(49_990), t + Duration::from_secs(10)), None);
        // 200 mWh in 60 s: 12 W
        assert!((p.watts(&c(49_800), t + Duration::from_secs(60)).unwrap() - 12.0).abs() < 0.01);
    }

    /// This machine's own battery and programs, printed.
    #[test]
    #[ignore]
    fn this_laptop() {
        println!("{:?} health {:?}", os::cell(), os::cell().and_then(|c| c.health()));
        let mut w = os::Work::new();
        w.sample();
        std::thread::sleep(Duration::from_secs(2));
        let t = Instant::now();
        let mut s = w.sample();
        let took = t.elapsed();
        s.sort_by(|a, b| b.1.total_cmp(&a.1));
        println!("{took:?} {:?}", &s[..s.len().min(8)]);
        assert!(!s.is_empty() && s.iter().all(|x| (0.0..=3.0).contains(&x.1)));
    }
}
