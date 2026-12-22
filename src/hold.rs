//! Tap or hold, for the NitroSense key. The laptop never says that it was let go; while it is
//! held it says "pressed" again and again, as a letter key does. So a second "pressed" after
//! the keyboard's repeat delay means it is held, and silence means it was a tap.

use std::time::{Duration, Instant};

#[derive(Debug, PartialEq)]
pub enum Is {
    /// a new press: a tap, unless `Held` follows
    First,
    /// still down since `First`; said once
    Held,
    /// the same press heard once more: nothing to do
    Echo,
}

/// One press can arrive twice within moments, from the keyboard and from the firmware.
const TWICE: Duration = Duration::from_millis(200);

pub struct Key {
    first: Option<Instant>,
    last: Option<Instant>,
    held: bool,
    /// the keyboard's repeat delay as the system has it set
    set: Duration,
    /// as measured on this key, once it was held
    seen: Option<Duration>,
    maybe: Option<Duration>,
}

impl Key {
    pub fn new(set: Duration) -> Key {
        Key { first: None, last: None, held: false, set, seen: None, maybe: None }
    }

    pub fn press(&mut self, now: Instant) -> Is {
        let gap = self.last.map(|t| now - t);
        self.last = Some(now);
        let quiet = (self.seen.unwrap_or(self.set) + TWICE).max(Duration::from_millis(700));
        let Some(first) = self.first.filter(|_| gap.is_some_and(|g| g <= quiet)) else {
            (self.first, self.held, self.maybe) = (Some(now), false, None);
            return Is::First;
        };
        if self.held {
            // two quick taps look the same at first; only a held key goes on at this pace
            if gap.is_some_and(|g| (15..150).contains(&g.as_millis())) {
                self.seen = self.maybe.take().or(self.seen);
            }
            return Is::Echo;
        }
        if now - first < TWICE {
            return Is::Echo;
        }
        self.held = true;
        self.maybe = Some(now - first);
        Is::Held
    }

    /// This press is dealt with: holding on does nothing more.
    pub fn done(&mut self) {
        self.held = true;
    }

    /// Not a press to act on (the key was being taught).
    pub fn skip(&mut self, now: Instant) {
        (self.first, self.last, self.held) = (Some(now), Some(now), true);
    }

    /// How long without a repeat makes it a tap.
    pub fn wait(&self) -> Duration {
        self.seen.map_or(self.set + Duration::from_millis(90), |d| d + Duration::from_millis(60))
    }

    /// Whether this key was seen repeating while held.
    pub fn repeats(&self) -> bool {
        self.seen.is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(k: &mut Key, start: Instant, at: &[u64]) -> Vec<Is> {
        at.iter().map(|ms| k.press(start + Duration::from_millis(*ms))).collect()
    }

    #[test]
    fn taps_and_holds() {
        use Is::*;
        let t = Instant::now();
        let mut k = Key::new(Duration::from_millis(500));
        // a tap that arrives twice, then another a second later
        assert_eq!(run(&mut k, t, &[0, 8, 1000]), [First, Echo, First]);
        assert_eq!(k.wait(), Duration::from_millis(590));
        // held for two seconds: one "held", and never a second press
        let mut held = vec![5000];
        held.extend((0..45).map(|i| 5480 + i * 33));
        let is = run(&mut k, t, &held);
        assert_eq!((&is[0], &is[1]), (&First, &Held));
        assert!(is[2..].iter().all(|i| *i == Echo));
        // and it knows this keyboard's delay from then on
        assert!(k.repeats());
        assert_eq!(k.wait(), Duration::from_millis(540));
        // let go, pressed again
        assert_eq!(run(&mut k, t, &[9000]), [First]);
    }

    #[test]
    fn two_quick_taps_teach_nothing() {
        let t = Instant::now();
        let mut k = Key::new(Duration::from_millis(500));
        assert_eq!(run(&mut k, t, &[0, 300]), [Is::First, Is::Held]);
        assert_eq!(run(&mut k, t, &[2000]), [Is::First]);
        assert!(!k.repeats());
    }

    #[test]
    fn dealt_with_or_taught() {
        let t = Instant::now();
        let mut k = Key::new(Duration::from_millis(1000));
        run(&mut k, t, &[0]);
        k.done();
        assert_eq!(run(&mut k, t, &[1000, 1033]), [Is::Echo, Is::Echo]);
        k.skip(t + Duration::from_millis(5000));
        assert_eq!(run(&mut k, t, &[5400, 7000]), [Is::Echo, Is::First]);
    }
}
