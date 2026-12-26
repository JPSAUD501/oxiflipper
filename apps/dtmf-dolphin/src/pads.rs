// SPDX-License-Identifier: GPL-3.0-only

//! The tones of telephones, as Momentum's app has them, and where each key is.

use oxiflipper_design::Key as Arrow;
use oxiflipper_kit::Both;

pub struct Pad {
    pub name: Both<&'static str>,
    /// Whose coins these are.
    pub country: Option<Both<&'static str>>,
    pub keys: &'static [Key],
}

pub struct Key {
    pub name: &'static str,
    /// In hertz. A key with one tone has a zero after it.
    pub tones: [u32; 2],
    /// None is for as long as the finger is on it.
    pub pulses: Option<Pulses>,
    pub row: u8,
    /// Of [`COLUMNS`].
    pub column: u8,
    pub width: u8,
}

/// How a coin sounds. All of it is heard, however short the key is down.
#[derive(Clone, Copy)]
pub struct Pulses {
    pub count: u16,
    /// Both in milliseconds.
    pub time: u16,
    pub gap: u16,
}

pub const COLUMNS: i32 = 4;
pub const ROWS: i32 = 4;

const fn key(name: &'static str, tones: [u32; 2], row: u8, column: u8, width: u8) -> Key {
    Key { name, tones, pulses: None, row, column, width }
}

/// A key as wide as the pad.
const fn wide(name: &'static str, tones: [u32; 2], row: u8) -> Key {
    key(name, tones, row, 0, COLUMNS as u8)
}

const fn coin(name: &'static str, tones: [u32; 2], row: u8, count: u16, time: u16, gap: u16) -> Key {
    Key { pulses: Some(Pulses { count, time, gap }), ..wide(name, tones, row) }
}

const US: [u32; 2] = [1700, 2200];
const CANADA: [u32; 2] = [2200, 0];
const UK: [u32; 2] = [1000, 0];

/// In the order of Momentum's menu.
pub const PADS: &[Pad] = &[
    Pad {
        name: Both { english: "Phone keys", portuguese: "Telefone" },
        country: None,
        keys: &[
            key("1", [697, 1209], 0, 0, 1),
            key("2", [697, 1336], 0, 1, 1),
            key("3", [697, 1477], 0, 2, 1),
            key("A", [697, 1633], 0, 3, 1),
            key("4", [770, 1209], 1, 0, 1),
            key("5", [770, 1336], 1, 1, 1),
            key("6", [770, 1477], 1, 2, 1),
            key("B", [770, 1633], 1, 3, 1),
            key("7", [852, 1209], 2, 0, 1),
            key("8", [852, 1336], 2, 1, 1),
            key("9", [852, 1477], 2, 2, 1),
            key("C", [852, 1633], 2, 3, 1),
            key("*", [941, 1209], 3, 0, 1),
            key("0", [941, 1336], 3, 1, 1),
            key("#", [941, 1477], 3, 2, 1),
            key("D", [941, 1633], 3, 3, 1),
        ],
    },
    Pad {
        name: Both { english: "Blue box", portuguese: "Blue box" },
        country: None,
        keys: &[
            key("1", [700, 900], 0, 0, 1),
            key("2", [700, 1100], 0, 1, 1),
            key("3", [900, 1100], 0, 2, 1),
            key("4", [700, 1300], 1, 0, 1),
            key("5", [900, 1300], 1, 1, 1),
            key("6", [1100, 1300], 1, 2, 1),
            key("7", [700, 1500], 2, 0, 1),
            key("8", [900, 1500], 2, 1, 1),
            key("9", [1100, 1500], 2, 2, 1),
            key("0", [1300, 1500], 3, 1, 1),
            key("KP", [1100, 1700], 0, 3, 1),
            key("ST", [1500, 1700], 1, 3, 1),
            key("2600", [2600, 0], 3, 2, 2),
        ],
    },
    Pad {
        name: Both { english: "Red box", portuguese: "Red box" },
        country: Some(Both { english: "US", portuguese: "EUA" }),
        keys: &[
            coin("Nickel", US, 0, 1, 66, 0),
            coin("Dime", US, 1, 2, 66, 66),
            coin("Quarter", US, 2, 5, 33, 33),
            coin("Dollar", US, 3, 1, 650, 0),
        ],
    },
    Pad {
        name: Both { english: "Red box", portuguese: "Red box" },
        country: Some(Both { english: "UK", portuguese: "Reino Unido" }),
        keys: &[coin("10p", UK, 0, 1, 200, 0), coin("50p", UK, 1, 1, 350, 0)],
    },
    Pad {
        name: Both { english: "Red box", portuguese: "Red box" },
        country: Some(Both { english: "Canada", portuguese: "Canadá" }),
        keys: &[
            coin("Nickel", CANADA, 0, 1, 66, 0),
            coin("Dime", CANADA, 1, 2, 66, 66),
            coin("Quarter", CANADA, 2, 5, 33, 33),
        ],
    },
    Pad {
        name: Both { english: "Other tones", portuguese: "Outros tons" },
        country: None,
        keys: &[
            wide("CCITT 11", [700, 1700], 0),
            wide("CCITT 12", [900, 1700], 1),
            wide("CCITT KP2", [1300, 1700], 2),
            wide("EAS", [853, 960], 3),
        ],
    },
];

impl Key {
    /// How many columns are between this key and another place in its row.
    fn distance(&self, column: u8) -> u8 {
        let last = self.column + self.width - 1;
        self.column.saturating_sub(column).max(column.saturating_sub(last))
    }
}

/// The key that this arrow goes to. At the edge it is the same one.
pub fn go(keys: &[Key], from: usize, arrow: Arrow) -> usize {
    let here = &keys[from];
    let ahead = keys.iter().enumerate().filter(|(_, key)| match arrow {
        Arrow::Up => key.row + 1 == here.row,
        Arrow::Down => key.row == here.row + 1,
        Arrow::Left => key.row == here.row && key.column < here.column,
        Arrow::Right => key.row == here.row && key.column > here.column,
        Arrow::Ok | Arrow::Back => false,
    });
    ahead.min_by_key(|(_, key)| key.distance(here.column)).map_or(from, |(at, _)| at)
}
