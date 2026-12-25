// SPDX-License-Identifier: GPL-3.0-only

use core::ops::Deref;

/// What a job wants next. Whoever has the wires does it, and then asks again.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Step<T> {
    /// Select the chip, send these bytes, do what `then` says, and let go of the chip. What was read is given to the
    /// next `step`, and it is nothing when nothing was read.
    Exchange { send: Head, then: Then },
    /// Leave the chip alone for at least so many milliseconds.
    Wait(u16),
    /// It is over, and how it ended.
    Done(T),
}

/// What goes on after the first bytes, while the chip stays selected.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Then {
    Nothing,
    /// Read so many bytes, which only the job understands. There are three at most.
    Answer(usize),
    /// Read what is in the chip at this place. It is for whoever started the job, and the job only counts it.
    Content(Span),
    /// Send what the file has at this place.
    File(Span),
}

/// A piece of the memory, or of the file with what is in it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Span {
    pub at: u32,
    pub count: usize,
}

/// A command with its address.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Head {
    bytes: [u8; Self::LONGEST],
    length: usize,
}

impl Then {
    /// How many bytes are read.
    pub const fn reads(self) -> usize {
        match self {
            Self::Answer(count) | Self::Content(Span { count, .. }) => count,
            Self::Nothing | Self::File(_) => 0,
        }
    }
}

impl Head {
    const LONGEST: usize = 5;

    pub(crate) fn new(bytes: &[u8]) -> Self {
        let mut head = Self { bytes: [0; Self::LONGEST], length: 0 };
        head.push(bytes);
        head
    }

    /// The command and then the lowest bytes of the address, the highest of them first.
    pub(crate) fn with_address(command: u8, address: u32, bytes: usize) -> Self {
        let mut head = Self::new(&[command]);
        head.push(&address.to_be_bytes()[4 - bytes..]);
        head
    }

    fn push(&mut self, bytes: &[u8]) {
        for (place, byte) in self.bytes[self.length..].iter_mut().zip(bytes) {
            *place = *byte;
            self.length += 1;
        }
    }
}

impl Deref for Head {
    type Target = [u8];

    fn deref(&self) -> &[u8] {
        &self.bytes[..self.length]
    }
}
