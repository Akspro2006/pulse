//! Where each key is: in Pulse's picture of the keyboard, by its scan code, and by its cell
//! in the light frame of the two makes of per-key keyboard. Used to light keys, never to
//! note which key was pressed.

/// A key's scan code (set 1); 0x100 is added for the E0 keys.
pub type Scan = u16;
const E: Scan = 0x100;

/// Scan codes of the keys in the window's picture, in the order `picture` builds it.
/// 0: no single key there to colour.
#[rustfmt::skip]
const PICTURE: [Scan; 100] = [
    // Esc, F1..F12, Print, Del, and the four above the number pad (media keys)
    0x01, 0x3B, 0x3C, 0x3D, 0x3E, 0x3F, 0x40, 0x41, 0x42, 0x43, 0x44, 0x57, 0x58, E | 0x37, E | 0x53,
    E | 0x10, E | 0x22, E | 0x19, 0,
    // ` 1..0 - = Backspace, number pad
    0x29, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08, 0x09, 0x0A, 0x0B, 0x0C, 0x0D, 0x0E,
    0x45, E | 0x35, 0x37, 0x4A,
    0x0F, 0x10, 0x11, 0x12, 0x13, 0x14, 0x15, 0x16, 0x17, 0x18, 0x19, 0x1A, 0x1B, 0x2B,
    0x47, 0x48, 0x49, 0x4E,
    0x3A, 0x1E, 0x1F, 0x20, 0x21, 0x22, 0x23, 0x24, 0x25, 0x26, 0x27, 0x28, 0x1C,
    0x4B, 0x4C, 0x4D,
    0x2A, 0x2C, 0x2D, 0x2E, 0x2F, 0x30, 0x31, 0x32, 0x33, 0x34, 0x35, 0x36, E | 0x48,
    0x4F, 0x50, 0x51, E | 0x1C,
    // Ctrl, Fn, Win, Alt, Space, Alt, Menu, Left, Down, Right, number pad 0 and .
    0x1D, 0xFF, E | 0x5B, 0x38, 0x39, E | 0x38, E | 0x5D, E | 0x4B, E | 0x50, E | 0x4D,
    0x52, 0x53,
];

/// A key in the window's picture; places and sizes in key widths.
pub struct Key {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub zone: usize,
    pub scan: Scan,
}

/// The keyboard as the window draws it: a Nitro 5's, with a number pad.
pub fn picture() -> Vec<Key> {
    let mut keys = Vec::new();
    let zone = |x: f32| if x >= 15.1 { 3 } else { ((x / 5.0) as usize).min(2) };
    let mut row = |y: f32, h: f32, widths: &[f32], start: f32| {
        let mut x = start;
        for w in widths {
            keys.push(Key { x, y, w: *w, h, zone: zone(x + w / 2.0), scan: PICTURE[keys.len()] });
            x += w;
        }
    };
    row(0.0, 0.75, &[1.0; 15], 0.0);
    row(0.0, 0.75, &[1.0; 4], 15.25);
    row(0.8, 1.0, &[1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 2.0], 0.0);
    row(0.8, 1.0, &[1.0; 4], 15.25);
    row(1.8, 1.0, &[1.5, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.5], 0.0);
    row(1.8, 1.0, &[1.0; 3], 15.25);
    row(1.8, 2.0, &[1.0], 18.25);
    row(2.8, 1.0, &[1.75, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 2.25], 0.0);
    row(2.8, 1.0, &[1.0; 3], 15.25);
    row(3.8, 1.0, &[2.25, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.75, 1.0], 0.0);
    row(3.8, 1.0, &[1.0; 3], 15.25);
    row(3.8, 2.0, &[1.0], 18.25);
    row(4.8, 1.0, &[1.0, 1.0, 1.0, 1.0, 6.0, 1.0, 1.0, 1.0, 1.0, 1.0], 0.0);
    row(4.8, 1.0, &[2.0, 1.0], 15.25);
    keys
}

/// The two makes of per-key keyboard number their light cells differently. Both count in
/// columns of six from the left, so a cell's column also says where it is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Make {
    /// Sunrex (USB vendor 05AF)
    Sunrex,
    /// Chicony (USB vendor 04F2)
    Chicony,
}

pub const CELLS: usize = 128;

/// (scan code, Sunrex cell, Chicony cell); 255: not known
#[rustfmt::skip]
const CELL: [(Scan, u8, u8); 102] = [
    (0x01, 0, 5), (0x29, 1, 4), (0x0F, 2, 3), (0x3A, 3, 2), (0x2A, 4, 1), (0x1D, 5, 0),
    (0x3B, 6, 11), (0x02, 7, 10), (0x10, 8, 15), (0x1E, 9, 20), (0x56, 10, 255), (0xFF, 11, 6),
    (0x3C, 12, 17), (0x03, 13, 16), (0x11, 14, 21), (0x1F, 15, 26), (0x2C, 16, 19), (E | 0x5B, 17, 12),
    (0x3D, 18, 23), (0x04, 19, 22), (0x12, 20, 27), (0x20, 21, 32), (0x2D, 22, 25), (0x38, 23, 18),
    (0x3E, 24, 29), (0x05, 25, 28), (0x13, 26, 33), (0x21, 27, 38), (0x2E, 28, 31),
    (0x3F, 30, 35), (0x06, 31, 34), (0x14, 32, 39), (0x22, 33, 44), (0x2F, 34, 37),
    (0x40, 36, 41), (0x07, 37, 40), (0x15, 38, 45), (0x23, 39, 50), (0x30, 40, 43), (0x39, 41, 24),
    (0x41, 42, 47), (0x08, 43, 46), (0x16, 44, 51), (0x24, 45, 56), (0x31, 46, 49),
    (0x42, 48, 53), (0x09, 49, 52), (0x17, 50, 57), (0x25, 51, 62), (0x32, 52, 55),
    (0x43, 54, 59), (0x0A, 55, 58), (0x18, 56, 63), (0x26, 57, 68), (0x33, 58, 61), (E | 0x38, 59, 60),
    (0x44, 60, 65), (0x0B, 61, 64), (0x19, 62, 69), (0x27, 63, 74), (0x34, 64, 67), (E | 0x5D, 65, 72),
    (0x57, 66, 71), (0x0C, 67, 255), (0x1A, 68, 75), (0x28, 69, 80), (0x35, 70, 73),
    (0x58, 72, 77), (0x0D, 73, 76), (0x1B, 74, 81), (E | 0x37, 78, 83), (E | 0x52, 84, 89),
    (0x2B, 87, 13), (0x36, 88, 85), (E | 0x4B, 89, 84), (E | 0x53, 90, 95), (0x0E, 91, 82),
    (0x1C, 93, 86), (E | 0x48, 94, 90), (E | 0x50, 95, 96), (E | 0x10, 96, 104), (0x47, 98, 99),
    (0x4B, 99, 101), (0x4F, 100, 100), (E | 0x4D, 101, 102), (E | 0x22, 102, 105), (0x45, 103, 112),
    (0x48, 104, 111), (0x4C, 105, 110), (0x50, 106, 109), (0x52, 107, 108), (E | 0x19, 108, 103),
    (E | 0x35, 109, 118), (0x49, 110, 117), (0x4D, 111, 116), (0x51, 112, 115), (0x53, 113, 114),
    (0x37, 115, 124), (0x4A, 116, 123), (0x4E, 117, 122), (E | 0x1C, 119, 120), (E | 0x1D, 255, 78),
];

pub fn cell_of(scan: Scan, make: Make) -> Option<usize> {
    let c = CELL.iter().find(|c| c.0 == scan).map(|c| if make == Make::Sunrex { c.1 } else { c.2 })?;
    (c != 255).then_some(c as usize)
}

/// The key of the window's picture that each cell shows: its own, else the nearest.
pub fn cell_keys(make: Make) -> [usize; CELLS] {
    let spots = crate::keyart::spots();
    let mut keys = std::array::from_fn(|c| {
        // one make counts a column from the top, the other from the bottom
        let row = if make == Make::Sunrex { c % 6 } else { 5 - c % 6 };
        let (x, y) = (cell_x(c), (row as f32 + 0.5) / 6.0);
        let far = |i: usize| ((spots[i].x - x) * 3.3).powi(2) + (spots[i].y - y).powi(2);
        (0..spots.len()).min_by(|a, b| far(*a).total_cmp(&far(*b))).unwrap()
    });
    for (i, s) in spots.iter().enumerate() {
        if let Some(c) = cell_of(s.scan, make) {
            keys[c] = i;
        }
    }
    keys
}

/// How far from the left a cell is, 0..1.
pub fn cell_x(cell: usize) -> f32 {
    ((cell / 6) as f32 / 20.0).min(1.0)
}

#[cfg(test)]
/// Which of the four zones a place between left (0) and right (1) belongs to.
pub fn zone_at(x: f32) -> usize {
    ((x * 4.0) as usize).min(3)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_key_and_cell_once() {
        let mut keys: Vec<Scan> = picture().iter().map(|k| k.scan).filter(|s| *s != 0).collect();
        let n = keys.len();
        keys.sort();
        keys.dedup();
        assert_eq!(keys.len(), n);
        for make in [Make::Sunrex, Make::Chicony] {
            let mut cells: Vec<usize> = CELL.iter().filter_map(|c| cell_of(c.0, make)).collect();
            let n = cells.len();
            assert!(cells.iter().all(|c| *c < CELLS));
            cells.sort();
            cells.dedup();
            assert_eq!(cells.len(), n, "{make:?}");
        }
    }

    #[test]
    fn keys_sit_where_they_are() {
        for make in [Make::Sunrex, Make::Chicony] {
            let zone = |s| zone_at(cell_x(cell_of(s, make).unwrap()));
            assert_eq!(zone(0x01), 0); // Esc
            assert_eq!(zone(0x14), 1); // T
            assert_eq!(zone(0x4D), 3); // number pad 6
        }
    }
}
