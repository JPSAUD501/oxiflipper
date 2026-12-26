// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_nfc::Cycles;

use crate::Load;

/// A moment of a clock that counts the cycles of the field, 13.56 million a second, and starts again after 316 seconds.
/// Only moments less than half of that apart can be compared.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct Moment(pub u32);

impl Moment {
    pub const fn plus(self, time: Cycles) -> Self {
        Self(self.0.wrapping_add(time.0))
    }

    pub const fn minus(self, time: Cycles) -> Self {
        Self(self.0.wrapping_sub(time.0))
    }

    /// How long ago another one was.
    pub const fn since(self, earlier: Self) -> Cycles {
        Cycles(self.0.wrapping_sub(earlier.0))
    }

    /// Whether this is that moment, or comes after it.
    pub const fn has_reached(self, other: Self) -> bool {
        self.0.wrapping_sub(other.0) < 1 << 31
    }
}

/// The interrupt line of the chip, and the clock that says when it rose.
///
/// Its futures can be dropped at any moment.
#[expect(async_fn_in_trait, reason = "who sends such a future to an interrupt names the type, and then it is known")]
pub trait Line {
    /// When it rose, as the clock has it.
    type Rise: Copy;

    fn now(&self) -> Moment;

    /// Waits until the line is high, and says since when it is. It answers at once when it is high already. Nothing
    /// is when the other moment came first.
    ///
    /// The time is noted where the line rises, and not when a task gets to it: the answer of a card is counted from
    /// it. A rise that is over is of no use to anybody.
    async fn rise(&mut self, until: Moment) -> Option<Self::Rise>;

    /// The moment of a rise, which was not long ago. It is asked for on its own because most answers do without it, and a
    /// card has no time for what it does not need.
    fn moment(&self, rise: Self::Rise) -> Moment;

    /// Not before that moment. Later is fine.
    async fn wait(&mut self, until: Moment);
}

/// The interrupt line and the data line to the chip, while it only passes on what the antenna hears and does. It has no
/// other way to be an ISO15693 card, or one of type A with a parity of its own.
///
/// Its futures can be dropped at any moment, and then nothing is played any more.
#[expect(async_fn_in_trait, reason = "who sends such a future to an interrupt names the type, and then it is known")]
pub trait Wires {
    /// How long before an answer starts [`play`](Self::play) has to be asked for it.
    const LEAD: Cycles;

    /// Takes both lines from the SPI and from [`Line`]. The data line is low, and the pauses count from here on.
    fn open(&mut self);

    /// Gives them back.
    fn close(&mut self);

    /// When the reader's next pause began, which is where the interrupt line rises. Nothing is when the other moment
    /// came first.
    ///
    /// Two can be 19 microseconds apart, so they are kept until somebody asks for them.
    async fn pause(&mut self, until: Moment) -> Option<Moment>;

    /// Plays an answer that starts at exactly that moment.
    async fn play(&mut self, at: Moment, load: Load<'_>);
}
