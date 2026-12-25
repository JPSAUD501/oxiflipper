// SPDX-License-Identifier: GPL-3.0-only

use crate::{Act, Answer, Job, Model, Op, Rom, Speed, Step};

pub(crate) const READ_MEMORY: u8 = 0xF0;

/// A reset, some bytes to the key, and then some from it.
///
/// Every command of a key fits in one, because the next reset ends whatever the key was doing.
#[derive(Clone, Debug)]
pub struct Exchange {
    speed: Speed,
    sent: [u8; Self::LONGEST],
    sends: u8,
    got: [u8; Self::LONGEST],
    gets: u8,
    pause: u32,
    /// The reset is the first step.
    at: u8,
}

impl Exchange {
    /// How many bytes go either way at most: the number of a key, a command with an address, and a page of memory.
    pub const LONGEST: usize = 48;

    pub const fn new(speed: Speed) -> Self {
        Self { speed, sent: [0; Self::LONGEST], sends: 0, got: [0; Self::LONGEST], gets: 0, pause: 0, at: 0 }
    }

    /// Tells one key to listen to what follows. None is all of them, which is only right when there is one.
    #[must_use]
    pub fn to(self, rom: Option<Rom>) -> Self {
        const MATCH: u8 = 0x55;
        const SKIP: u8 = 0xCC;
        match rom {
            Some(rom) => self.send(&[MATCH]).send(&rom.0),
            None => self.send(&[SKIP]),
        }
    }

    /// What does not fit is not sent.
    #[must_use]
    pub fn send(mut self, bytes: &[u8]) -> Self {
        for (place, byte) in self.sent.iter_mut().skip(self.sends.into()).zip(bytes) {
            *place = *byte;
            self.sends += 1;
        }
        self
    }

    /// How many bytes to read at the end, and no more than [`LONGEST`](Self::LONGEST).
    #[must_use]
    pub fn read(mut self, count: usize) -> Self {
        self.gets = count.min(Self::LONGEST) as u8;
        self
    }

    /// For how long the wire is left alone between what was sent and what is read, or at the end.
    #[must_use]
    pub const fn pause(mut self, pause: u32) -> Self {
        self.pause = pause;
        self
    }

    /// Asks the only key on the wire for its number.
    pub(crate) fn read_rom(speed: Speed) -> Self {
        const READ_ROM: u8 = 0x33;
        Self::new(speed).send(&[READ_ROM]).read(8)
    }

    /// Tells every key that can to go on at overdrive speed.
    pub(crate) fn hurry() -> Self {
        const OVERDRIVE_SKIP: u8 = 0x3C;
        Self::new(Speed::Regular).send(&[OVERDRIVE_SKIP])
    }

    /// Reads from a place in the memory on.
    pub(crate) fn read_memory(self, model: Model, place: usize, count: usize) -> Self {
        let (address, length) = model.address(place);
        self.send(&[READ_MEMORY]).send(&address[..length]).read(count)
    }

    fn step(&self) -> Step<<Self as Job>::Outcome> {
        let act = match self.at {
            0 => Act::Reset,
            at if at <= self.sends => Act::Write(self.sent[usize::from(at) - 1]),
            at if at <= self.sends + self.gets => Act::Read,
            _ => return Step::Done(Some(self.got)),
        };
        Step::Do(Op { act, speed: self.speed, pause: if self.at == self.sends { self.pause } else { 0 } })
    }
}

impl Job for Exchange {
    /// What the key said, with zeros after it. None when no key said that it is there.
    type Outcome = Option<[u8; Self::LONGEST]>;

    fn begin(&mut self) -> Step<Self::Outcome> {
        self.at = 0;
        self.step()
    }

    fn go_on(&mut self, answer: Answer) -> Step<Self::Outcome> {
        match answer {
            Answer::Present(false) | Answer::Held => return Step::Done(None),
            Answer::Byte(byte) => self.got[usize::from(self.at - self.sends) - 1] = byte,
            Answer::Present(true) | Answer::Nothing | Answer::Bit(_) => {}
        }
        self.at += 1;
        self.step()
    }
}

/// The number in the answer to [`Exchange::read_rom`].
pub(crate) fn rom(got: &[u8; Exchange::LONGEST]) -> Rom {
    Rom(core::array::from_fn(|place| got[place]))
}
