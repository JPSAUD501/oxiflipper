// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_ui::Beside;

/// A place beside the front, with a task and a desk of its own. All four can be busy at once, for as long as no two need
/// the same part of the device. Two that share a place never are.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Side {
    /// The 5 V on the header.
    FiveVolts,
    /// A radio that listens on under the options of its area, and behind the lock what moves there.
    Listening,
    /// The signal by which others find this Flipper.
    Beacon,
    /// What a program asked for and has no screen, and a file of the card that the computer has as a disk. A program that
    /// asks meanwhile hears that the device is busy.
    Asked,
}

/// What becomes of one that cannot begin, or has to give way, because its place or a part of the device is taken.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Taken {
    /// It begins by itself as soon as it can, and nobody hears of the wait: the person still wants it, and there is
    /// nothing that they could do for it.
    Waits,
    /// The program that asked hears that the device is busy, and may ask again. Nothing waits for it here, because by then
    /// the person may be doing something else.
    IsRefused,
}

impl Side {
    pub const ALL: [Self; 4] = [Self::FiveVolts, Self::Listening, Self::Beacon, Self::Asked];

    /// The place of each thing that can go on beside a screen, and what becomes of it when that is taken.
    pub(crate) const fn of(beside: Beside) -> (Self, Taken) {
        match beside {
            Beside::FiveVolts => (Self::FiveVolts, Taken::Waits),
            // A radio that says where it heard something has the GPS in its own job. So nobody has both of these at once.
            Beside::Listening | Beside::Gps => (Self::Listening, Taken::Waits),
            // Nothing listens under a screen that is locked.
            Beside::Lock => (Self::Listening, Taken::Waits),
            Beside::Beacon => (Self::Beacon, Taken::Waits),
            Beside::Disk => (Self::Asked, Taken::Waits),
            Beside::Asked => (Self::Asked, Taken::IsRefused),
        }
    }
}
