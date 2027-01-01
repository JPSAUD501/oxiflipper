// SPDX-License-Identifier: GPL-3.0-only

//! Whole cards of 125 kHz and whole contact keys for an app that wants them: it reads them, keeps them in the files of the
//! Flipper, writes them and is them. All of it is in the package of the app, and the firmware only has the antenna and the
//! contact, which are [`Rfid`](oxiflipper_kit::Rfid) and [`ContactKeys`](oxiflipper_kit::ContactKeys).
//!
//! Nothing here waits. The app gives all of its news to [`Tags`] or [`Keys`], wakes when they want it, and gives them that
//! too. So its own keys always work.
//!
//! What takes one call needs nothing from here: a card is [`Card::waves`](oxiflipper_kit::rfid::Card::waves) for
//! [`OnCoil::Load`](oxiflipper_kit::OnCoil::Load), and the gaps that write, lock or open a blank, which
//! [`t5577`](oxiflipper_kit::rfid::t5577) and [`em4305`](oxiflipper_kit::rfid::em4305) make, go through
//! [`waves`](oxiflipper_kit::rfid::waves()) to [`OnCoil::Ask`](oxiflipper_kit::OnCoil::Ask).

#![no_std]
#![forbid(unsafe_code)]

mod keys;
mod tags;
mod tape;
mod wire;

pub use keys::Keys;
pub use tags::Tags;
pub use tape::{Recording, play};

/// What [`Tags`] and [`Keys`] tell the app.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Seen<T> {
    /// This is there. While it stays it comes once.
    There(T),
    /// It is not there any more.
    Gone,
    /// How one try went to write to a blank. The next one comes by itself.
    Tried(Try),
    /// It was read back, and is right.
    Written,
}

/// What came of one try to write to a blank.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Try {
    /// Nothing is there that answers.
    Nothing,
    /// Something answers, and it is not what it should become. A key with a memory is left as it is then.
    Other,
    /// It is there, and does not take it: it may be locked, or no blank.
    Refused,
    /// It was taken away before the end, so it has only a part.
    Part,
    /// It takes longer than it does with a good blank, so maybe it is held to the wrong place.
    Slow,
}

/// Something that is held to the device, and when it was last seen.
#[derive(Clone, Copy)]
struct There<T>(Option<(T, u32)>);

impl<T: Copy + PartialEq> There<T> {
    fn sees(&mut self, thing: T, now: u32) -> Option<Seen<T>> {
        let before = self.0.replace((thing, now));
        before.is_none_or(|(before, _)| before != thing).then_some(Seen::There(thing))
    }

    /// It is gone only once it was away for so long.
    fn misses(&mut self, patience: u32, now: u32) -> Option<Seen<T>> {
        self.0.take_if(|(_, last)| now.wrapping_sub(*last) >= patience).map(|_| Seen::Gone)
    }
}

/// By a clock that goes round.
const fn is_over(time: u32, now: u32) -> bool {
    now.wrapping_sub(time) < 1 << 31
}
