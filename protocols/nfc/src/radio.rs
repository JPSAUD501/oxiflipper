// SPDX-License-Identifier: GPL-3.0-only

use crate::{Cycles, Frame};

/// How the bits are put on the field.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Technology {
    /// ISO14443 type A.
    A,
    /// ISO14443 type B. ST25TB cards use it too.
    B,
    /// FeliCa.
    F,
    /// ISO15693.
    V,
}

/// A reader: it says what to do next, and is told what came back. It never waits.
///
/// It can be left at any moment, and what it read until then is still in it.
pub trait Reader {
    /// The next thing to do. A [`Step::Send`] stays the same one until something was heard.
    fn next(&mut self) -> Step<'_>;

    /// What came after a [`Step::Send`].
    fn heard(&mut self, heard: Heard<'_>);
}

#[derive(Clone, Copy, Debug)]
pub enum Step<'a> {
    Send(Send<'a>),
    /// Turn the field off for at least this long, so that the card forgets everything, and on again.
    Reset(Cycles),
    /// Have the field on, which goes on when it is not, and say nothing for about this long. Then the reader is asked again.
    Wait(Cycles),
    Over,
}

#[derive(Clone, Copy, Debug)]
pub struct Send<'a> {
    pub technology: Technology,
    pub frame: &'a Frame,
    /// How long the air has to be quiet before it: from the end of the last frame, whoever sent it, or from the moment
    /// the field came on.
    pub gap: Cycles,
    pub listen: Listen,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Listen {
    /// From the end of the frame that was sent to the start of the answer. After it, there will be none.
    pub within: Cycles,
    pub receive: Receive,
}

/// What the radio does with the parity bits of type A, and with cards that answer together. Other technologies have
/// neither, and only know the first.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Receive {
    /// It checks the parity and throws it away.
    Checked,
    /// It keeps the parity as part of the frame when it is not the odd one.
    Kept,
    /// It says at which bit two cards sent different things.
    ///
    /// The answer goes on from the bit where the question ended, which can be in the middle of a byte. The frame has
    /// only the bits that were heard, and the first one of them is the lowest of its first byte.
    Collisions,
}

#[derive(Clone, Copy, Debug)]
pub enum Heard<'a> {
    Frame(&'a Frame),
    /// Several cards answered at once, and at this bit they were not of the same opinion. What comes before it is right.
    Collision {
        frame: &'a Frame,
        at: usize,
    },
    /// Something was there, and is no frame: a wrong parity, too long, or cut in the middle.
    Broken,
    /// Nothing started in the time that there was for it.
    Silence,
}

/// A card: it is told what the reader sent, and says what to answer and when. It never waits.
pub trait Card {
    /// A whole frame. When its parity is not the odd one it is part of the frame, because it can be encrypted. What is
    /// no frame is not for the card, which stays silent.
    fn heard(&mut self, frame: &Frame) -> Reply<'_>;

    /// Comes after each [`Card::heard`], when its answer is on its way, or when it was silent. No reader waits for what is
    /// done here, so whatever the answer does not need belongs here, such as writing down what was said.
    fn answered(&mut self, _question: &Frame) {}

    /// The radio answered the questions that choose this card by itself. That of the Flipper does it in type A and FeliCa.
    /// The other cards choose for themselves, and this changes nothing for them.
    fn chosen(&mut self) {}

    /// New random numbers, for a card that makes some up. They come at the start, after each field, and before each
    /// [`Card::chosen`]. Until then it goes on from the ones that it had.
    fn stir(&mut self, _random: u64) {}

    /// The field is gone, and with it all that the card remembers without its battery.
    fn field_lost(&mut self);
}

#[derive(Clone, Copy, Debug)]
pub enum Reply<'a> {
    Send {
        frame: &'a Frame,
        /// From the end of the reader's frame to the start of this one. Type A has more moments than this one, each
        /// 128 cycles after the other. When several cards are asked for their number, it has to be this one.
        after: Cycles,
        /// Then the card is asleep, as in [`Reply::Sleep`].
        is_last: bool,
    },
    Silence,
    /// The card only hears the questions that choose one, so the radio can go back to answering them by itself.
    Sleep,
}

/// Why there is no answer, or none that is of use.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Trouble {
    /// There is no card, or it left.
    Gone,
    /// There is a card, and it does not answer this.
    Silent,
    /// What it says does not come through, and asking again did not help.
    Damaged,
    /// It says what no card may say here.
    Unexpected,
    /// It says more than there is memory for, or was to be told more.
    TooLong,
    /// Another card is there now.
    OtherCard,
    /// It is a card of another kind.
    OtherKind,
}
