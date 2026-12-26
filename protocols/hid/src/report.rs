// SPDX-License-Identifier: GPL-3.0-only

use core::ops::Deref;
use oxiflipper_stays::Stays;

use crate::{Buttons, Key, Media, Modifiers};

/// The way to the computer. The same report has other bytes in each.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Link {
    Usb,
    /// The cable, to a computer that asked for the boot protocol: a BIOS, that knows only the simplest keyboard.
    UsbBoot,
    Bluetooth,
}

/// What is pressed at the same time, each in a place of its own. A place that gets free stays so until the next press,
/// so that the others do not move.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub struct Slots<T, const N: usize>([Option<T>; N]);

/// All that is pressed on the keyboard.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug, Stays)]
pub struct Keyboard {
    pub modifiers: Modifiers,
    pub keys: Slots<Key, 6>,
}

/// The buttons that are pressed, and how far it went since the last report: to the right, down, and the wheel up.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug, Stays)]
pub struct Mouse {
    pub buttons: Buttons,
    pub x: i8,
    pub y: i8,
    pub wheel: i8,
}

/// What the device sends to the computer.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Report {
    Keyboard(Keyboard),
    Mouse(Mouse),
    Media(Slots<Media, 2>),
}

/// The bytes of a report for one [`Link`].
#[derive(Clone, Copy, Debug)]
pub struct Bytes {
    bytes: [u8; 9],
    from: usize,
    to: usize,
}

/// The lamps of a keyboard. The computer says which are on.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug, Stays)]
pub struct Lamps {
    pub num_lock: bool,
    pub caps_lock: bool,
    pub scroll_lock: bool,
}

impl<T, const N: usize> Default for Slots<T, N> {
    fn default() -> Self {
        Self([const { None }; N])
    }
}

impl<T: Copy + PartialEq, const N: usize> Slots<T, N> {
    /// False when there is no place left. Something that is pressed already stays where it is.
    pub fn press(&mut self, item: T) -> bool {
        if self.contains(item) {
            return true;
        }
        let free = self.0.iter_mut().find(|slot| slot.is_none());
        free.map(|slot| *slot = Some(item)).is_some()
    }

    /// False when it was not pressed.
    pub fn release(&mut self, item: T) -> bool {
        let slot = self.0.iter_mut().find(|slot| **slot == Some(item));
        slot.map(|slot| *slot = None).is_some()
    }

    pub fn contains(&self, item: T) -> bool {
        self.0.contains(&Some(item))
    }

    pub fn is_empty(&self) -> bool {
        self.0.iter().all(Option::is_none)
    }

    /// Each place with what is in it, for whoever carries them somewhere else.
    pub const fn places(&self) -> &[Option<T>; N] {
        &self.0
    }

    pub const fn of(places: [Option<T>; N]) -> Self {
        Self(places)
    }
}

impl Report {
    /// The number of the report, which tells the three apart. By Bluetooth each has a characteristic of its own, and the
    /// number is not among the bytes.
    pub const fn number(&self) -> u8 {
        match self {
            Self::Keyboard(_) => 1,
            Self::Mouse(_) => 2,
            Self::Media(_) => 3,
        }
    }

    /// None when the link has no way to say it, because the boot protocol only knows keys.
    pub fn bytes(&self, link: Link) -> Option<Bytes> {
        let mut bytes = [0; 9];
        bytes[0] = self.number();
        let to = match (self, link) {
            (Self::Keyboard(keyboard), _) => {
                bytes[1] = keyboard.modifiers.bits();
                for (byte, key) in bytes[3..].iter_mut().zip(keyboard.keys.0) {
                    *byte = key.map_or(0, Key::usage);
                }
                9
            }
            (_, Link::UsbBoot) => return None,
            (Self::Mouse(mouse), _) => {
                bytes[1] = mouse.buttons.bits();
                for (byte, distance) in bytes[2..].iter_mut().zip([mouse.x, mouse.y, mouse.wheel]) {
                    *byte = distance.cast_unsigned();
                }
                5
            }
            (Self::Media(keys), _) => {
                for (pair, key) in bytes[1..].as_chunks_mut().0.iter_mut().zip(keys.0) {
                    *pair = key.map_or(0, Media::usage).to_le_bytes();
                }
                // By Bluetooth the device says that it has one place, and by cable two.
                if link == Link::Bluetooth { 3 } else { 5 }
            }
        };
        Some(Bytes { bytes, from: usize::from(link != Link::Usb), to })
    }
}

impl Deref for Bytes {
    type Target = [u8];

    fn deref(&self) -> &[u8] {
        self.bytes.get(self.from..self.to).unwrap_or(&[])
    }
}

impl Lamps {
    /// What the computer sent to the keyboard, or None when that is not about lamps.
    pub fn read(link: Link, bytes: &[u8]) -> Option<Self> {
        let bits = match (link, bytes) {
            (Link::Usb, [1, bits, ..]) | (Link::UsbBoot | Link::Bluetooth, [bits, ..]) => *bits,
            _ => return None,
        };
        let is_on = |lamp: u8| bits & (1 << lamp) != 0;
        Some(Self { num_lock: is_on(0), caps_lock: is_on(1), scroll_lock: is_on(2) })
    }
}
