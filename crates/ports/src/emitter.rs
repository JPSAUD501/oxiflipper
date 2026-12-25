// SPDX-License-Identifier: GPL-3.0-only

use core::future::poll_fn;
use core::task::{Context, Poll};

use oxiflipper_signal::{Carrier, Pulse, Source};

use crate::{Stop, Stopped};

/// What shows that somebody who may send asked for it, on this screen, just now. The shell makes it, for a key or for a
/// paired agent, and it cannot be copied. It comes to the task that has the drivers with the work, and never from there.
/// Nothing else has any business to implement this.
pub trait Permit {}

/// Something that sends pulses, such as the infrared light.
pub trait Emitter {
    fn start(&mut self, carrier: Carrier);

    /// Takes the pulses that come next, as many as there is room for and at least one, or wakes the one who asked when
    /// there is room.
    fn poll_play(&mut self, cx: &mut Context<'_>, pulses: &[Pulse]) -> Poll<Result<usize, Late>>;

    /// Ready when so many microseconds or fewer are left of what it took. With 0, all of it is out.
    fn poll_left(&mut self, cx: &mut Context<'_>, microseconds: u32) -> Poll<Result<(), Late>>;

    /// Stops at once, also in the middle of a pulse, and leaves everything off.
    fn rest(&mut self);
}

/// The next pulses did not come in time, so what went out has a hole and no receiver understands it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Late;

/// Why a signal did not go out whole.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Unsent<E> {
    Stopped,
    Late,
    /// The source has no more, such as a file on a card that was pulled out.
    Source(E),
}

/// Lets a job send, for as long as the permit is there and nobody said stop. The task that has the drivers makes it, so the
/// job cannot send past Back, whatever it does.
pub struct Sender<'p> {
    emitter: &'p mut dyn Emitter,
    stop: &'p Stop,
}

impl<'p> Sender<'p> {
    pub fn new(emitter: &'p mut dyn Emitter, _permit: &'p impl Permit, stop: &'p Stop) -> Self {
        Self { emitter, stop }
    }

    /// Sends all that the source has. A key that is let go is for the source to notice, because only it knows where a
    /// code ends.
    ///
    /// The source is asked for each pulse as late as it can be. If it was asked for as many as fit, a key that is let go
    /// would send on for seconds, as a code of a held key can be four pulses.
    pub async fn play<S: Source>(&mut self, carrier: Carrier, source: &mut S) -> Result<(), Unsent<S::Error>> {
        const PIECE: usize = 32;
        /// In microseconds. For so long something else can keep the job from its turn. A starting point.
        const AHEAD: u32 = 50_000;

        let playing = async || {
            let mut playing = Playing { emitter: self.emitter, is_started: false };
            let mut pulses = [Pulse::low(0); PIECE];
            let mut is_over = false;
            while !is_over {
                playing.wait(AHEAD).await?;
                let (mut count, mut length) = (0, 0);
                while let Some(place) = pulses.get_mut(count..=count).filter(|_| length < AHEAD) {
                    if source.fill(place).await.map_err(Unsent::Source)? == 0 {
                        is_over = true;
                        break;
                    }
                    length = place.iter().fold(length, |length, pulse| length.saturating_add(pulse.length()));
                    count += 1;
                }
                playing.play(carrier, &pulses[..count]).await?;
            }
            playing.wait(0).await
        };
        self.stop.race(playing).await.unwrap_or_else(|Stopped| Err(Unsent::Stopped))
    }
}

/// Whatever ends this, the emitter is off after it.
struct Playing<'e> {
    emitter: &'e mut dyn Emitter,
    is_started: bool,
}

impl Playing<'_> {
    async fn play<E>(&mut self, carrier: Carrier, pulses: &[Pulse]) -> Result<(), Unsent<E>> {
        // Not before there is something to send, so that a file that cannot be read turns nothing on.
        if !self.is_started && !pulses.is_empty() {
            self.emitter.start(carrier);
            self.is_started = true;
        }
        let mut left = pulses;
        while !left.is_empty() {
            let taken = poll_fn(|cx| self.emitter.poll_play(cx, left)).await.map_err(|Late| Unsent::Late)?;
            left = left.get(taken..).unwrap_or_default();
        }
        Ok(())
    }

    async fn wait<E>(&mut self, microseconds: u32) -> Result<(), Unsent<E>> {
        if !self.is_started {
            return Ok(());
        }
        poll_fn(|cx| self.emitter.poll_left(cx, microseconds)).await.map_err(|Late| Unsent::Late)
    }
}

impl Drop for Playing<'_> {
    fn drop(&mut self) {
        if self.is_started {
            self.emitter.rest();
        }
    }
}
