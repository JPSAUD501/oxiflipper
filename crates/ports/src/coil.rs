// SPDX-License-Identifier: GPL-3.0-only

use core::future::poll_fn;
use core::task::{Context, Poll};

use oxiflipper_signal::{Carrier, Pulse};

use crate::{Heard, Late, Permit};

/// The 125 kHz antenna, which reads a card, writes a blank, and is a card for a reader. Only one of these at a time, as
/// there is one antenna and one set of timers for all of them.
///
/// A driver writes this. Its functions never wait: they answer, or say that they will wake the one who asked. A job
/// never names it, and uses the guards below, which rest it when they are dropped. The lengths are microseconds, and the
/// pulses are whole [`CYCLE`](oxiflipper_signal)s of the field where the field is the clock.
///
/// What each side promises about time, since the driver has to keep it:
///
/// - **Reading.** [`listen`](Coil::listen) raises a field of the given carrier and captures how a card near it loads
///   that field. A pulse is a high time and a period, as the receiver reads them. The field takes a while to be worth
///   listening to, and it is the caller who waits that out before it believes what it hears
///   ([`Reader::SETTLE`](oxiflipper_rfid)).
/// - **Writing a blank.** [`start_write`](Coil::start_write) raises the field, and it stays raised until
///   [`rest`](Coil::rest), so a read can follow a write with no drop in between. The pulses are the gaps: a high pulse is
///   the field on, a low one is a gap of exactly its length, true to within one cycle. The chip reads the time between
///   two gaps, so a gap that is off by a cycle is a bit that is off. The field is on after the last pulse.
/// - **Being a card.** [`start_load`](Coil::start_load) answers a reader's field by loading it. The pulses are counted
///   in the reader's waves, not in time, because a card has no clock but the field. [`Late`] is when the next pulses did
///   not come before the reader's wave needed them, so the card said a wave of nothing.
/// - **A reader's field.** [`poll_reader`](Coil::poll_reader) tells whether a reader is near. Whether it can tell while
///   it is a card at the same time is for the driver to say, and is not known for this chip yet.
/// - **Resting.** [`rest`](Coil::rest) turns the field off at once, in the middle of a pulse too, and stops being a card.
pub trait Coil {
    /// Raises a field of `field` and listens for a card. Nothing follows a read but [`rest`](Coil::rest) or another
    /// [`listen`](Coil::listen).
    fn listen(&mut self, field: Carrier);

    /// Gives what was heard since the last time, or wakes the one who asked when there is something.
    fn poll_hear(&mut self, cx: &mut Context<'_>, into: &mut [Pulse]) -> Poll<Heard>;

    /// Raises a field of `field` to write a blank. The field stays raised until [`rest`](Coil::rest).
    fn start_write(&mut self, field: Carrier);

    /// Takes the gap pulses that come next, as many as there is room for and at least one, or wakes the one who asked
    /// when there is room. A high pulse is the field on, a low one a gap.
    fn poll_write(&mut self, cx: &mut Context<'_>, pulses: &[Pulse]) -> Poll<Result<usize, Late>>;

    /// Ready when all of the gaps that were given have gone out, with the field left on.
    fn poll_written(&mut self, cx: &mut Context<'_>) -> Poll<Result<(), Late>>;

    /// Gets ready to turn the coil on and off with no wave of its own: in a high pulse of [`poll_write`](Coil::poll_write)
    /// a current goes through it, and in a low one none. After the last pulse it is off, and also when the pulses came
    /// too late. False when the driver cannot. How long a current may go on is for the caller to see to.
    fn start_bare(&mut self) -> bool {
        false
    }

    /// Keeps the field as it is after a write, and starts to capture a card, so a read-back follows a write without the
    /// field dropping.
    fn read_on(&mut self);

    /// Starts to be a card for a reader's field.
    fn start_load(&mut self);

    /// Takes the pulses that the card loads next, counted in the reader's waves, as many as there is room for and at
    /// least one, or wakes the one who asked. [`Late`] when it ran dry.
    fn poll_load(&mut self, cx: &mut Context<'_>, pulses: &[Pulse]) -> Poll<Result<usize, Late>>;

    /// Whether a reader's field is felt, waking the one who asked when that is other than `known`.
    fn poll_reader(&mut self, cx: &mut Context<'_>, known: bool) -> Poll<bool>;

    /// How many Hz the field has that [`poll_reader`](Coil::poll_reader) said is there, as of its last look. None when
    /// there is no field, and from a driver that cannot tell.
    fn frequency(&self) -> Option<u32> {
        None
    }

    /// Stops at once, turns the field off, and stops being a card.
    fn rest(&mut self);
}

/// Reads a card until it is dropped. The field is off after it.
pub struct Reading<'p> {
    coil: &'p mut dyn Coil,
}

impl<'p> Reading<'p> {
    pub fn new(coil: &'p mut dyn Coil, field: Carrier) -> Self {
        coil.listen(field);
        Self { coil }
    }

    pub async fn hear(&mut self, into: &mut [Pulse]) -> Heard {
        poll_fn(|cx| self.coil.poll_hear(cx, into)).await
    }

    /// Whether a reader's field is felt, which a card may want to know before it reads.
    pub async fn reader(&mut self, known: bool) -> bool {
        poll_fn(|cx| self.coil.poll_reader(cx, known)).await
    }
}

impl Drop for Reading<'_> {
    fn drop(&mut self) {
        self.coil.rest();
    }
}

/// Writes a blank and reads it back, with the field never dropping in between. The field is off after it is dropped.
///
/// A blank does not say whether it took a write, so the read-back is how a write is judged. The caller gives the gaps,
/// waits for the field to settle, and then hears the card.
pub struct Blanking<'p> {
    coil: &'p mut dyn Coil,
    is_reading: bool,
}

impl<'p> Blanking<'p> {
    pub fn new(coil: &'p mut dyn Coil, _permit: &'p impl Permit, field: Carrier) -> Self {
        coil.start_write(field);
        Self { coil, is_reading: false }
    }

    /// Without a field: see [`Coil::start_bare`]. Nobody can be heard after it.
    pub fn bare(coil: &'p mut dyn Coil, _permit: &'p impl Permit) -> Option<Self> {
        coil.start_bare().then_some(Self { coil, is_reading: false })
    }

    /// Writes all of the gaps. They are an iterator, because no write has to fit in memory.
    pub async fn write(&mut self, gaps: &mut impl Iterator<Item = Pulse>) -> Result<(), Late> {
        const PIECE: usize = 32;
        let mut buffer = [Pulse::low(0); PIECE];
        loop {
            let count = buffer.iter_mut().zip(&mut *gaps).map(|(place, gap)| *place = gap).count();
            let mut left = &buffer[..count];
            while !left.is_empty() {
                let taken = poll_fn(|cx| self.coil.poll_write(cx, left)).await?;
                left = left.get(taken..).unwrap_or_default();
            }
            if count < PIECE {
                break;
            }
        }
        poll_fn(|cx| self.coil.poll_written(cx)).await
    }

    /// Hears the card that is there now, with the field still on from the write.
    pub async fn hear(&mut self, into: &mut [Pulse]) -> Heard {
        if !self.is_reading {
            self.coil.read_on();
            self.is_reading = true;
        }
        poll_fn(|cx| self.coil.poll_hear(cx, into)).await
    }
}

impl Drop for Blanking<'_> {
    fn drop(&mut self) {
        self.coil.rest();
    }
}

/// Feels for the field of a reader until it is dropped, and never loads it.
pub struct Watching<'p> {
    coil: &'p mut dyn Coil,
}

impl<'p> Watching<'p> {
    pub fn new(coil: &'p mut dyn Coil) -> Self {
        coil.start_load();
        Self { coil }
    }

    /// Whether a reader's field is felt, waking when that is other than `known`.
    pub async fn reader(&mut self, known: bool) -> bool {
        poll_fn(|cx| self.coil.poll_reader(cx, known)).await
    }

    /// See [`Coil::frequency`].
    pub fn frequency(&self) -> Option<u32> {
        self.coil.frequency()
    }
}

impl Drop for Watching<'_> {
    fn drop(&mut self) {
        self.coil.rest();
    }
}

/// Is a card for a reader until it is dropped. The field is let go after it.
pub struct Loading<'p> {
    coil: &'p mut dyn Coil,
}

impl<'p> Loading<'p> {
    pub fn new(coil: &'p mut dyn Coil, _permit: &'p impl Permit) -> Self {
        coil.start_load();
        Self { coil }
    }

    /// Loads the field with what the source gives, until the source has no more or until it ran [`Late`]. A card's
    /// pulses have no end, so this is what sends until the guard is dropped.
    pub async fn load(&mut self, pulses: &mut impl Iterator<Item = Pulse>) -> Result<(), Late> {
        const PIECE: usize = 32;
        let mut buffer = [Pulse::low(0); PIECE];
        loop {
            let count = buffer.iter_mut().zip(&mut *pulses).map(|(place, pulse)| *place = pulse).count();
            let mut left = &buffer[..count];
            while !left.is_empty() {
                let taken = poll_fn(|cx| self.coil.poll_load(cx, left)).await?;
                left = left.get(taken..).unwrap_or_default();
            }
            if count < PIECE {
                return Ok(());
            }
        }
    }

    /// Whether a reader's field is felt, waking when that is other than `known`.
    pub async fn reader(&mut self, known: bool) -> bool {
        poll_fn(|cx| self.coil.poll_reader(cx, known)).await
    }

    /// Loads the field from `pulses`, and stops to say so the first time a reader's field is other than `known`. Gives
    /// the new state, or `None` when the source has no more. [`Late`] when the card ran dry before the next pulses came.
    ///
    /// Loading and watching the reader share the one antenna, so they are not two calls that run at once. This is the
    /// one that does both: between the pulses that it loads, it looks whether a reader came or went.
    pub async fn load_until_reader(
        &mut self,
        pulses: &mut impl Iterator<Item = Pulse>,
        known: bool,
    ) -> Result<Option<bool>, Late> {
        const PIECE: usize = 32;
        let mut buffer = [Pulse::low(0); PIECE];
        let mut filled = 0;
        let mut sent = 0;
        let mut done = false;
        poll_fn(|cx| {
            if let Poll::Ready(near) = self.coil.poll_reader(cx, known) {
                return Poll::Ready(Ok(Some(near)));
            }
            loop {
                if sent == filled {
                    if done {
                        return Poll::Ready(Ok(None));
                    }
                    filled = buffer.iter_mut().zip(&mut *pulses).map(|(place, pulse)| *place = pulse).count();
                    sent = 0;
                    done = filled < PIECE;
                    if filled == 0 {
                        return Poll::Ready(Ok(None));
                    }
                }
                match self.coil.poll_load(cx, &buffer[sent..filled]) {
                    Poll::Ready(Ok(taken)) => sent += taken,
                    Poll::Ready(Err(late)) => return Poll::Ready(Err(late)),
                    Poll::Pending => return Poll::Pending,
                }
            }
        })
        .await
    }
}

impl Drop for Loading<'_> {
    fn drop(&mut self) {
        self.coil.rest();
    }
}
