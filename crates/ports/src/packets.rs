// SPDX-License-Identifier: GPL-3.0-only

use core::future::poll_fn;
use core::task::{Context, Poll};

use crate::{Barred, Limits, Permit, Stop, Tuning, Untuned, Used};

/// A radio under 1 GHz that finds, checks and builds packets by itself, so a job has bytes and no pulses. It is the radio
/// of [`Radio`](crate::Radio), and does one of the two at a time.
pub trait Packets {
    /// Stops what it does, goes to a frequency, and hears packets from then on. The registers have to be of a preset for
    /// packets, and nothing of it is heard on the speaker.
    fn listen(&mut self, to: &Tuning<'_>) -> Result<Used, Untuned>;

    /// Gives the next one whose checksum is right, or wakes the one who asked when there may be one.
    fn poll_hear(&mut self, cx: &mut Context<'_>, into: &mut [u8; LONGEST_PACKET]) -> Poll<Result<Packet, RadioGone>>;

    /// Whether one is on its way in, or came and was not given yet. To send now would cut it.
    fn is_hearing(&mut self) -> bool;

    /// Stops listening, and sends one off where it was tuned to. Some of it may be on the air before this returns.
    fn send(&mut self, bytes: &[u8], limits: Limits) -> Result<(), Unheard>;

    /// Ready when all of it is out. The radio is silent then.
    fn poll_gone(&mut self, cx: &mut Context<'_>) -> Poll<Result<(), RadioGone>>;

    /// Stops at once, also in the middle of a packet, and leaves the radio off.
    fn rest(&mut self);
}

/// In bytes. Upstream's own link takes one less.
pub const LONGEST_PACKET: usize = 61;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Packet {
    /// How many bytes it has, at the start of the buffer.
    pub length: usize,
    /// In tenths of a dBm.
    pub strength: i16,
    /// How well the bits could be told apart, from 0, which is the best, to 127, as the chip counts it.
    pub quality: u8,
}

/// The radio does not answer any more, or does not do what it was told.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct RadioGone;

/// Why a packet did not go out whole.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Unheard {
    Stopped,
    Barred(Barred),
    /// It is empty, or longer than [`LONGEST_PACKET`].
    Length,
    Gone,
}

/// Hears packets on one frequency until it is dropped, but for as long as it sends one.
pub struct Exchange<'p> {
    radio: &'p mut dyn Packets,
    to: Tuning<'p>,
}

impl<'p> Exchange<'p> {
    pub fn new(radio: &'p mut dyn Packets, to: Tuning<'p>) -> Result<Self, Untuned> {
        radio.listen(&to)?;
        Ok(Self { radio, to })
    }

    /// The next packet. Dropped halfway, it loses nothing.
    pub async fn hear(&mut self, into: &mut [u8; LONGEST_PACKET]) -> Result<Packet, RadioGone> {
        poll_fn(|cx| self.radio.poll_hear(cx, into)).await
    }

    /// As [`Packets::is_hearing`].
    pub fn is_hearing(&mut self) -> bool {
        self.radio.is_hearing()
    }

    /// Sends one packet, for as long as nobody says stop, and listens again however that ends.
    pub async fn send(
        &mut self,
        bytes: &[u8],
        limits: Limits,
        _permit: &impl Permit,
        stop: &Stop,
    ) -> Result<(), Unheard> {
        let sending = async || {
            let sending = Sending { radio: self.radio, to: &self.to };
            sending.radio.send(bytes, limits)?;
            poll_fn(|cx| sending.radio.poll_gone(cx)).await.map_err(|RadioGone| Unheard::Gone)
        };
        stop.race(sending).await.unwrap_or(Err(Unheard::Stopped))
    }
}

impl Drop for Exchange<'_> {
    fn drop(&mut self) {
        self.radio.rest();
    }
}

struct Sending<'e, 'p> {
    radio: &'e mut dyn Packets,
    to: &'e Tuning<'p>,
}

impl Drop for Sending<'_, '_> {
    fn drop(&mut self) {
        // One that is gone says so to whoever listens next.
        let _ = self.radio.listen(self.to);
    }
}
