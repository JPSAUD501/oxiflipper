// SPDX-License-Identifier: GPL-3.0-only

use core::num::{NonZeroU8, NonZeroU16};
use core::ops::{BitOr, BitOrAssign};
use oxiflipper_stays::Stays;

/// A key by its place on a keyboard. Which letter comes out is up to the layout that the computer is set to.
///
/// The numbers are those of page 7 of USB's HID Usage Tables, and the names say what is on an American keyboard.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub struct Key(NonZeroU8);

/// Keys that change what another one means. They have bits of their own and take no place among the six keys.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug, Stays)]
pub struct Modifiers(u8);

/// A key for sound, for the screen or for an app. The numbers are those of page 12 of USB's HID Usage Tables.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub struct Media(NonZeroU16);

/// The buttons of the mouse.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug, Stays)]
pub struct Buttons(u8);

const fn key(usage: u8) -> Key {
    match NonZeroU8::new(usage) {
        Some(usage) => Key(usage),
        None => panic!("no key has the number zero"),
    }
}

const fn media(usage: u16) -> Media {
    match NonZeroU16::new(usage) {
        Some(usage) => Media(usage),
        None => panic!("no media key has the number zero"),
    }
}

impl Key {
    pub const A: Self = key(0x04);
    pub const ENTER: Self = key(0x28);
    pub const ESCAPE: Self = key(0x29);
    pub const BACKSPACE: Self = key(0x2A);
    pub const TAB: Self = key(0x2B);
    pub const SPACE: Self = key(0x2C);
    pub const CAPS_LOCK: Self = key(0x39);
    pub const F1: Self = key(0x3A);
    pub const F12: Self = key(0x45);
    pub const PRINT_SCREEN: Self = key(0x46);
    pub const SCROLL_LOCK: Self = key(0x47);
    pub const PAUSE: Self = key(0x48);
    pub const INSERT: Self = key(0x49);
    pub const HOME: Self = key(0x4A);
    pub const PAGE_UP: Self = key(0x4B);
    pub const DELETE: Self = key(0x4C);
    pub const END: Self = key(0x4D);
    pub const PAGE_DOWN: Self = key(0x4E);
    pub const RIGHT: Self = key(0x4F);
    pub const LEFT: Self = key(0x50);
    pub const DOWN: Self = key(0x51);
    pub const UP: Self = key(0x52);
    pub const NUM_LOCK: Self = key(0x53);
    pub const MENU: Self = key(0x65);
    pub const F13: Self = key(0x68);
    pub const F24: Self = key(0x73);

    /// None for zero, which is no key.
    pub const fn new(usage: u8) -> Option<Self> {
        match NonZeroU8::new(usage) {
            Some(usage) => Some(Self(usage)),
            None => None,
        }
    }

    /// F1 to F24.
    pub const fn function(number: u8) -> Option<Self> {
        match number {
            1..=12 => Self::new(Self::F1.usage() + number - 1),
            13..=24 => Self::new(Self::F13.usage() + number - 13),
            _ => None,
        }
    }

    /// A digit of the numeric keypad, 0 to 9.
    pub const fn keypad(digit: u8) -> Option<Self> {
        match digit {
            0 => Self::new(0x62),
            1..=9 => Self::new(0x58 + digit),
            _ => None,
        }
    }

    pub const fn usage(self) -> u8 {
        self.0.get()
    }
}

impl Modifiers {
    pub const NONE: Self = Self(0);
    pub const LEFT_CTRL: Self = Self(1 << 0);
    pub const LEFT_SHIFT: Self = Self(1 << 1);
    pub const LEFT_ALT: Self = Self(1 << 2);
    /// The Windows key, or Command on a Mac.
    pub const LEFT_GUI: Self = Self(1 << 3);
    pub const RIGHT_CTRL: Self = Self(1 << 4);
    pub const RIGHT_SHIFT: Self = Self(1 << 5);
    /// AltGr, where the layout has one.
    pub const RIGHT_ALT: Self = Self(1 << 6);
    pub const RIGHT_GUI: Self = Self(1 << 7);

    pub const fn new(bits: u8) -> Self {
        Self(bits)
    }

    pub const fn bits(self) -> u8 {
        self.0
    }

    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }

    pub const fn without(self, other: Self) -> Self {
        Self(self.0 & !other.0)
    }
}

impl Media {
    pub const POWER: Self = media(0x30);
    pub const RESET: Self = media(0x31);
    pub const SLEEP: Self = media(0x32);
    pub const SNAPSHOT: Self = media(0x65);
    pub const BRIGHTNESS_UP: Self = media(0x6F);
    pub const BRIGHTNESS_DOWN: Self = media(0x70);
    pub const PLAY: Self = media(0xB0);
    pub const PAUSE: Self = media(0xB1);
    pub const NEXT_TRACK: Self = media(0xB5);
    pub const PREVIOUS_TRACK: Self = media(0xB6);
    pub const STOP: Self = media(0xB7);
    pub const EJECT: Self = media(0xB8);
    pub const PLAY_PAUSE: Self = media(0xCD);
    pub const MUTE: Self = media(0xE2);
    pub const VOLUME_UP: Self = media(0xE9);
    pub const VOLUME_DOWN: Self = media(0xEA);
    pub const LOG_OFF: Self = media(0x019C);
    pub const EXIT: Self = media(0x0204);
    pub const HOME: Self = media(0x0223);
    pub const BACK: Self = media(0x0224);
    pub const FORWARD: Self = media(0x0225);
    pub const REFRESH: Self = media(0x0227);
    /// The key with the globe on an Apple keyboard, which is also its Fn.
    pub const GLOBE: Self = media(0x029D);

    /// None for zero, which is no key, and for what is more than the device says it has.
    pub const fn new(usage: u16) -> Option<Self> {
        match NonZeroU16::new(usage) {
            Some(number) if usage <= crate::descriptor::LAST_MEDIA => Some(Self(number)),
            _ => None,
        }
    }

    pub const fn usage(self) -> u16 {
        self.0.get()
    }
}

impl Buttons {
    pub const NONE: Self = Self(0);
    pub const LEFT: Self = Self(1 << 0);
    pub const RIGHT: Self = Self(1 << 1);
    /// The wheel, pressed.
    pub const MIDDLE: Self = Self(1 << 2);

    pub const fn new(bits: u8) -> Self {
        Self(bits)
    }

    pub const fn bits(self) -> u8 {
        self.0
    }

    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }

    pub const fn without(self, other: Self) -> Self {
        Self(self.0 & !other.0)
    }
}

impl BitOr for Modifiers {
    type Output = Self;

    fn bitor(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }
}

impl BitOrAssign for Modifiers {
    fn bitor_assign(&mut self, other: Self) {
        *self = *self | other;
    }
}

impl BitOr for Buttons {
    type Output = Self;

    fn bitor(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }
}
