// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_signal::Pulse;

use crate::{Part, Refusal, infrared::Signal};

/// What came of the hardware that the app uses, for [`App::news`](crate::App::news). An app takes what it asked for, and
/// all other news are nothing to it, so there can be more of them later.
#[derive(Clone, Copy, PartialEq, Debug)]
#[non_exhaustive]
pub enum News<'a> {
    /// What a key began with this part is over: a signal, a card that the device was, a pin that it drove. What the app
    /// listens to goes on. It does not come for what the app stopped itself.
    Ended(Part, Ending),
    /// The part itself is gone, and all that the app did with it: the radio on top was pulled out.
    Lost(Part, Refusal),
    /// A button of a remote. While it stays down the same one comes again and again.
    Infrared(Signal<'a>),
    /// Marks and pauses as they came, in pieces, from [`Part::Infrared`] or [`Part::SubGhz`]. A mark is high.
    Pulses(Part, &'a [Pulse]),
}

/// Why something is over.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Ending {
    /// All of it was done, or the key that it was for came up.
    Whole,
    /// The person went back, opened the panel, or locked the device.
    Stopped,
    /// It did not work, or not to its end.
    Refused(Refusal),
}
