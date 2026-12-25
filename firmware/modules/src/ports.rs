// SPDX-License-Identifier: GPL-3.0-only

//! What the work of an area may ask of the device. Each port is a trait that can be reached from a module, so it waits by
//! being asked again. The area never sees that: it calls the `async` functions beside each trait.

use core::future::{Future, poll_fn};
use core::task::{Context, Poll};

use oxiflipper_signal::{Carrier, Pulse, Source};

pub struct Ports<'p> {
    pub files: &'p mut dyn Files,
    pub infrared: &'p mut dyn Infrared,
}

pub trait Files {
    /// Writes what the file has from this offset on, and says how many bytes. It is none at the end of the file.
    ///
    /// Until it is ready it is only asked again for the same, or not at all.
    fn poll_read(
        &mut self,
        path: &str,
        from: u32,
        into: &mut [u8],
        context: &mut Context<'_>,
    ) -> Poll<Result<usize, Unread>>;
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Unread {
    NoCard,
    NoFile,
}

pub trait Infrared {
    /// Waits for pulses, listening from the first time it is asked, and says how many there are. It is none when nothing
    /// came for as long as `oxiflipper_infrared::SILENCE`: most codes are only over then.
    fn poll_hear(&mut self, into: &mut [Pulse], context: &mut Context<'_>) -> Poll<Result<usize, Lost>>;

    /// Takes the pulses that come next, as many as there is room for, and sends from the first on. Without any it waits
    /// until all of them are out.
    fn poll_play(&mut self, carrier: Carrier, pulses: &[Pulse], context: &mut Context<'_>) -> Poll<usize>;

    /// The receiver and the light are off, whatever they were doing.
    fn rest(&mut self);
}

/// Pulses came faster than they were taken.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Lost;

impl dyn Files + '_ {
    pub fn read(&mut self, path: &str, from: u32, into: &mut [u8]) -> impl Future<Output = Result<usize, Unread>> {
        poll_fn(move |context| self.poll_read(path, from, into, context))
    }
}

impl dyn Infrared + '_ {
    /// It listens until this is dropped.
    pub fn listen(&mut self) -> Listening<'_> {
        Listening(Resting(self))
    }

    /// Sends the whole signal. When this is dropped before its end, nothing more goes out.
    pub async fn play<S: Source>(&mut self, carrier: Carrier, signal: &mut S) -> Result<(), S::Error> {
        let port = Resting(self);
        let mut pulses = [Pulse::low(0); 32];
        loop {
            let count = signal.fill(&mut pulses).await?;
            let mut left = &pulses[..count];
            loop {
                let taken = poll_fn(|context| port.0.poll_play(carrier, left, context)).await;
                left = &left[taken..];
                if left.is_empty() {
                    break;
                }
            }
            if count == 0 {
                return Ok(());
            }
        }
    }
}

pub struct Listening<'p>(Resting<'p>);

impl Listening<'_> {
    pub fn next(&mut self, into: &mut [Pulse]) -> impl Future<Output = Result<usize, Lost>> {
        poll_fn(|context| self.0.0.poll_hear(into, context))
    }
}

struct Resting<'p>(&'p mut (dyn Infrared + 'p));

impl Drop for Resting<'_> {
    fn drop(&mut self) {
        self.0.rest();
    }
}
