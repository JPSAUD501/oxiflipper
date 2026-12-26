// SPDX-License-Identifier: GPL-3.0-only

//! Which keys give a code on a computer, and when each one goes down.

use oxiflipper_hid::{Key, Modifiers};

use crate::codes::Code;
use crate::device::Stroke;

/// What the computer takes the keys for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Layout {
    Qwerty,
    Azerty,
    Qwertz,
    Czech,
    Dvorak,
    Hungarian,
    Slovak,
}

/// What comes after the code, and how fast all of it goes.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct Ends {
    pub enter: bool,
    pub tab: bool,
    pub is_slow: bool,
}

/// A code on its way to a computer.
pub struct Typing {
    code: Code,
    layout: Layout,
    ends: Ends,
    /// Which key is next.
    at: usize,
    is_down: bool,
}

/// By their place on an American keyboard, from A to Z.
const DVORAK: [u8; 26] = [
    0x04, 0x11, 0x0C, 0x0B, 0x07, 0x1C, 0x18, 0x0D, 0x0A, 0x06, 0x19, 0x13, 0x10, 0x0F, 0x16, 0x15, 0x1B, 0x12, 0x33,
    0x0E, 0x09, 0x37, 0x36, 0x05, 0x17, 0x38,
];

impl Layout {
    /// In the order of the numbers in the file.
    pub const ALL: [Self; 7] =
        [Self::Qwerty, Self::Azerty, Self::Qwertz, Self::Czech, Self::Dvorak, Self::Hungarian, Self::Slovak];

    pub fn new(number: u32) -> Option<Self> {
        Self::ALL.get(number as usize).copied()
    }

    /// As commands write it.
    pub const fn word(self) -> &'static str {
        match self {
            Self::Qwerty => "QWERTY",
            Self::Azerty => "AZERTY",
            Self::Qwertz => "QWERTZ",
            Self::Czech => "Czech",
            Self::Dvorak => "Dvorak",
            Self::Hungarian => "Hungarian",
            Self::Slovak => "Slovak",
        }
    }

    pub fn stroke(self, letter: u8) -> Option<Stroke> {
        // Where the digits only come with Shift.
        let digits_need_shift = matches!(self, Self::Azerty | Self::Czech | Self::Slovak);
        let (usage, shift) = match (letter, self) {
            (b'0', Self::Hungarian) => (0x35, false),
            (b'0', _) => (0x27, digits_need_shift),
            (b'1'..=b'9', _) => (0x1E + letter - b'1', digits_need_shift),
            (b'A'..=b'Z', Self::Dvorak) => (DVORAK[usize::from(letter - b'A')], true),
            (b'A', Self::Azerty) => (0x14, true),
            (b'Q', Self::Azerty) => (0x04, true),
            (b'W', Self::Azerty) => (0x1D, true),
            (b'Z', Self::Azerty) => (0x1A, true),
            (b'M', Self::Azerty) => (0x33, true),
            (b'Y', Self::Qwertz | Self::Czech | Self::Hungarian | Self::Slovak) => (0x1D, true),
            (b'Z', Self::Qwertz | Self::Czech | Self::Hungarian | Self::Slovak) => (0x1C, true),
            (b'A'..=b'Z', _) => (0x04 + letter - b'A', true),
            _ => return None,
        };
        let modifiers = if shift { Modifiers::LEFT_SHIFT } else { Modifiers::default() };
        Key::new(usage).map(|key| Stroke { key, modifiers })
    }
}

impl Ends {
    pub fn from_number(number: u32) -> Self {
        Self { enter: number & 1 != 0, tab: number & 2 != 0, is_slow: number & 4 != 0 }
    }

    pub fn number(self) -> u32 {
        u32::from(self.enter) | u32::from(self.tab) << 1 | u32::from(self.is_slow) << 2
    }
}

impl Typing {
    pub fn new(code: Code, layout: Layout, ends: Ends) -> Self {
        Self { code, layout, ends, at: 0, is_down: false }
    }

    fn stroke(&self, at: usize) -> Option<Stroke> {
        let code = self.code.as_str().as_bytes();
        if let Some(letter) = code.get(at) {
            return self.layout.stroke(*letter);
        }
        let ends = [(self.ends.enter, Key::ENTER), (self.ends.tab, Key::TAB)];
        let mut ends = ends.into_iter().filter(|(is_wanted, _)| *is_wanted);
        ends.nth(at - code.len()).map(|(_, key)| Stroke { key, modifiers: Modifiers::default() })
    }
}

/// The key to press now, or none to let go, and how many milliseconds later the next one is. The waits are those of
/// Momentum.
impl Iterator for Typing {
    type Item = (Option<Stroke>, u32);

    fn next(&mut self) -> Option<Self::Item> {
        let (down, up) = if self.ends.is_slow { (60, 100) } else { (30, 30) };
        if !self.is_down {
            let stroke = self.stroke(self.at)?;
            self.is_down = true;
            return Some((Some(stroke), down));
        }
        self.is_down = false;
        self.at += 1;
        // Before Enter there are two of them.
        let waits = if self.at == self.code.as_str().len() { 2 } else { 1 };
        Some((None, waits * up))
    }
}
