// SPDX-License-Identifier: GPL-3.0-only

use core::convert::Infallible;
use core::future::Future;

use crate::Pulse;

/// Finds codes in a signal, one pulse at a time.
///
/// Levels alternate. Two pulses of the same level in a row mean that something is missing between them, and the decoder
/// starts again by itself. Whoever loses pulses calls [`reset`](Self::reset), so that no code is made of two halves.
pub trait Decoder {
    /// A code, by value, because the signal goes on while somebody looks at it.
    type Found;

    fn feed(&mut self, pulse: Pulse) -> Option<Self::Found>;

    /// Nothing came for so long that nothing more belongs to this signal. Many codes have no mark at their end, and this
    /// is when they are over. The silence itself is still fed, with its whole length, once it ends.
    fn silence(&mut self) -> Option<Self::Found> {
        None
    }

    /// Forgets what it heard.
    fn reset(&mut self);
}

/// The pulses of one code. They end where the code does, which is the only place where sending may stop.
///
/// Two pulses of the same level in a row are one longer pulse.
pub trait Encoder: Iterator<Item = Pulse> {
    /// Goes on with what follows this code while the key is held: the same code again, or a short one that says so.
    fn again(&mut self);
}

/// Sends a code for as long as it is wanted, and always whole.
///
/// A receiver may only believe a code that comes more than once, so it goes out `least` times even if the key was only
/// touched. After that, `is_wanted` is asked at the end of each code.
#[derive(Debug)]
pub struct Repeat<E, W> {
    encoder: E,
    least: u32,
    is_wanted: W,
    is_over: bool,
}

impl<E: Encoder, W: FnMut() -> bool> Repeat<E, W> {
    pub fn new(encoder: E, least: u32, is_wanted: W) -> Self {
        Self { encoder, least, is_wanted, is_over: false }
    }
}

impl<E: Encoder, W: FnMut() -> bool> Iterator for Repeat<E, W> {
    type Item = Pulse;

    fn next(&mut self) -> Option<Pulse> {
        if self.is_over {
            return None;
        }
        if let Some(pulse) = self.encoder.next() {
            return Some(pulse);
        }
        self.least = self.least.saturating_sub(1);
        if self.least > 0 || (self.is_wanted)() {
            self.encoder.again();
            if let Some(pulse) = self.encoder.next() {
                return Some(pulse);
            }
        }
        self.is_over = true;
        None
    }
}

/// What is sent, a piece at a time, so that no signal has to fit in memory. Every encoder is one, and so is a file with
/// a recording, which has to wait for the card.
pub trait Source {
    /// Why there may be no next piece, such as a card that was pulled out.
    type Error;

    /// Writes the pulses that come next at the start of `pulses`, and says how many. The signal is over when it is none.
    fn fill(&mut self, pulses: &mut [Pulse]) -> impl Future<Output = Result<usize, Self::Error>>;
}

impl<I: Iterator<Item = Pulse>> Source for I {
    type Error = Infallible;

    async fn fill(&mut self, pulses: &mut [Pulse]) -> Result<usize, Infallible> {
        Ok(pulses.iter_mut().zip(self).map(|(place, pulse)| *place = pulse).count())
    }
}
