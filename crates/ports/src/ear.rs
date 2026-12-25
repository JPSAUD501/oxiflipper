// SPDX-License-Identifier: GPL-3.0-only

use core::future::poll_fn;
use core::task::{Context, Poll};

use oxiflipper_signal::Pulse;

/// Something that hears pulses: the infrared receiver, a radio, or a pin.
pub trait Ear {
    /// Starts to listen. Nothing for `silence` microseconds is told as [`Heard::Silence`].
    fn listen(&mut self, silence: u32);

    /// Gives what was heard since the last time, or wakes the one who asked when there is something.
    fn poll_hear(&mut self, cx: &mut Context<'_>, into: &mut [Pulse]) -> Poll<Heard>;

    /// Stops listening, forgets what nobody took, and turns off what it needed for it.
    fn rest(&mut self);
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Heard {
    /// This many pulses, at the start of the buffer. It is never zero.
    Pulses(usize),
    /// What was being heard is over. It is told once, before the pulse with the whole length of the silence.
    Silence,
    /// Some pulses came faster than they were taken, and are gone. What comes next does not follow what came before.
    Lost,
}

/// Listens until it is dropped.
pub struct Listening<'p> {
    ear: &'p mut dyn Ear,
}

impl<'p> Listening<'p> {
    pub fn new(ear: &'p mut dyn Ear, silence: u32) -> Self {
        ear.listen(silence);
        Self { ear }
    }

    pub async fn hear(&mut self, into: &mut [Pulse]) -> Heard {
        poll_fn(|cx| self.ear.poll_hear(cx, into)).await
    }
}

impl Drop for Listening<'_> {
    fn drop(&mut self) {
        self.ear.rest();
    }
}
