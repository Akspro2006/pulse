//! Game lighting: while a game with a profile is in front, the keys it is played with stand
//! out and the rest steps back. Pulse can't read a game's own key bindings, so it goes by the
//! usual keys for that kind of game, and the kind can be changed for each.

use crate::keyart::{KEYS, Rgb, spots};
use crate::keymap::Scan;
use std::sync::Mutex;

/// AppRule::keys: -1 off, 0 by the game's name, then these
pub const KINDS: [&str; 4] = ["Shooter", "MOBA", "Racing", "Adventure"];

const WASD: [Scan; 4] = [0x11, 0x1E, 0x1F, 0x20];
const ARROWS: [Scan; 4] = [0x148, 0x14B, 0x150, 0x14D];

/// The kind of game, 1.. as in KINDS; None: not known to be a game (a player, a browser).
fn kind_of(exe: &str, path: &str) -> Option<usize> {
    let e = exe.trim_end_matches(".exe");
    let any = |names: &[&str]| names.iter().any(|n| e.contains(n));
    // where game shops put their games
    let path = path.to_lowercase().replace('\\', "/");
    let shop = ["/steamapps/common/", "/epic games/", "/riot games/", "/xboxgames/", "/gog games/", "/gog galaxy/games/", "/ubisoft game launcher/games/", "/ea games/", "/battle.net/", "/rockstar games/", "/heroic/", "/lutris/", "/games/"]
        .iter()
        .any(|p| path.contains(p));
    if any(&["valorant", "cs2", "csgo", "r5apex", "fortnite", "overwatch", "rainbowsix", "tslgame", "destiny2", "bf2042", "bf6", "bfv", "deltaforce", "halo", "titanfall", "left4dead", "helldivers", "doometernal", "doomthedarkages"])
        || e == "cod" || e == "hl2"
    {
        Some(1)
    } else if any(&["league of legends", "dota2", "smite", "heroesofthestorm"]) {
        Some(2)
    } else if any(&["forza", "assettocorsa", "f1_", "needforspeed", "rocketleague", "thecrew", "beamng", "trackmania", "wreckfest"]) {
        Some(3)
    } else if shop || any(&["minecraft", "eldenring", "cyberpunk2077", "witcher3", "gta5", "gta_", "rdr2", "genshinimpact", "zenlesszonezero", "starrail", "bg3", "hogwartslegacy", "terraria", "roblox"]) {
        Some(4)
    } else {
        None
    }
}

/// The keys for moving (or for a MOBA's abilities), and the other important ones.
fn keys_of(kind: usize) -> (Vec<Scan>, Vec<Scan>) {
    match kind {
        // R G E Q, Space, Shift, Ctrl, 1 to 5
        1 => (WASD.to_vec(), vec![0x13, 0x22, 0x12, 0x10, 0x39, 0x2A, 0x1D, 0x02, 0x03, 0x04, 0x05, 0x06]),
        // Q W E R; D F B, Space, Tab, 1 to 6
        2 => (vec![0x10, 0x11, 0x12, 0x13], vec![0x20, 0x21, 0x30, 0x39, 0x0F, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07]),
        3 => ([WASD, ARROWS].concat(), vec![0x39, 0x2A, 0x2E]),
        // E F, Space, Shift, Tab, M, I
        _ => (WASD.to_vec(), vec![0x12, 0x21, 0x39, 0x2A, 0x0F, 0x32, 0x17]),
    }
}

#[derive(Clone, PartialEq, Debug)]
pub struct Look {
    /// each key's own colour; None steps back
    keys: Vec<Option<[u8; 3]>>,
    zones: [Option<[u8; 3]>; 4],
}

/// What the rest of the keyboard keeps of its light
const REST: f32 = 0.22;
/// On four zones a whole quarter stands for a few keys, so the others keep more
const REST_ZONES: f32 = 0.4;

impl Look {
    /// `kind` as in AppRule::keys.
    pub fn new(exe: &str, path: &str, kind: i8, colour: [u8; 3], brightness: u8) -> Option<Look> {
        let kind = match kind {
            k if k < 0 => return None,
            0 => kind_of(exe, path)?,
            k => (k as usize).min(KINDS.len()),
        };
        let b = brightness.min(100) as f32 / 100.0;
        let main = colour.map(|v| (v as f32 * b) as u8);
        // the others: the same colour, paler and dimmer
        let more = colour.map(|v| ((v as f32 * 0.45 + 255.0 * 0.55) * 0.55 * b) as u8);
        let (m, o) = keys_of(kind);
        let keys: Vec<_> = spots().iter().map(|s| if m.contains(&s.scan) { Some(main) } else if o.contains(&s.scan) { Some(more) } else { None }).collect();
        let mut zones = [None; 4];
        for s in spots().iter().filter(|s| m.contains(&s.scan)) {
            zones[s.zone] = Some(main);
        }
        Some(Look { keys, zones })
    }

    pub fn on_keys(&self, f: &mut [Rgb; KEYS]) {
        for (c, k) in f.iter_mut().zip(&self.keys) {
            *c = k.map_or(c.map(|v| v * REST), |k| k.map(f32::from));
        }
    }

    pub fn on_zones(&self, z: &mut [Rgb; 4]) {
        for (c, k) in z.iter_mut().zip(&self.zones) {
            *c = k.map_or(c.map(|v| v * REST_ZONES), |k| k.map(f32::from));
        }
    }
}

static NOW: Mutex<Option<Look>> = Mutex::new(None);

pub fn now() -> Option<Look> {
    NOW.lock().unwrap().clone()
}

/// True if this is a change.
pub fn set(l: Option<Look>) -> bool {
    let mut n = NOW.lock().unwrap();
    let new = *n != l;
    *n = l;
    new
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kinds() {
        assert_eq!(kind_of("valorant-win64-shipping.exe", ""), Some(1));
        assert_eq!(kind_of("dota2", ""), Some(2));
        assert_eq!(kind_of("forzahorizon5.exe", ""), Some(3));
        assert_eq!(kind_of("eldenring.exe", ""), Some(4));
        assert_eq!(kind_of("hades.exe", "D:\\SteamLibrary\\steamapps\\common\\Hades\\hades.exe"), Some(4));
        assert_eq!(kind_of("vlc.exe", "C:\\Program Files\\VideoLAN\\VLC\\vlc.exe"), None);
    }

    #[test]
    fn every_key_exists_and_the_rest_steps_back() {
        for k in 1..=KINDS.len() {
            let (m, o) = keys_of(k);
            for s in m.iter().chain(&o) {
                assert!(spots().iter().any(|p| p.scan == *s), "{k}: {s:#x}");
            }
            let l = Look::new("x.exe", "", k as i8, [255, 0, 0], 100).unwrap();
            let mut f = [[100.0; 3]; KEYS];
            l.on_keys(&mut f);
            assert_eq!(f.iter().filter(|c| **c == [255.0, 0.0, 0.0]).count(), m.len());
            assert_eq!(f.iter().filter(|c| c[0] < 30.0).count(), KEYS - m.len() - o.len());
            let mut z = [[100.0; 3]; 4];
            l.on_zones(&mut z);
            assert!(z.iter().any(|c| c[0] == 255.0) && z.iter().any(|c| c[0] < 50.0));
        }
        assert!(Look::new("x.exe", "", -1, [1; 3], 100).is_none());
    }
}
