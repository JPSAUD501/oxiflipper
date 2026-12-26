// SPDX-License-Identifier: GPL-3.0-only

//! The chips on one wire, and the one that the device is, as they cross.

use oxiflipper_kit::{
    Pin, Which, WireTalk,
    ibutton::{Chip, Command, Speed},
};

use crate::wire::{Bad, Crosses, Reader, Writer, crosses_as, crosses_whole};

/// What an app asks of [`OneWire`](oxiflipper_kit::OneWire). The answer has nothing more where nothing is said here. It
/// goes right after a [`Request::OneWire`](crate::Request::OneWire).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum WireUse<'a> {
    Open(Pin),
    /// Writes this, and then reads so many bytes, which the answer has. At most [`ROW`](crate::ROW) go each way. What is
    /// longer takes several of them, and only the first has a reset: a chip waits for as long as it takes.
    Talk {
        how: WireTalk,
        write: &'a [u8],
        read: u16,
    },
    /// The answer has what was on the wire, as a `bool`.
    Bit {
        bit: bool,
        speed: Speed,
    },
    /// The answer has the number of a chip, or none.
    Next {
        which: Which,
        after: Option<[u8; 8]>,
    },
    Be {
        pin: Pin,
        number: [u8; 8],
        knows_overdrive: bool,
        commands: Commands<'a>,
    },
    Answer {
        code: u8,
        says: &'a [u8],
    },
}

/// The commands that the chip knows which the device is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Commands<'a> {
    all: [Command<'a>; Chip::COMMANDS],
    count: usize,
}

const NOTHING: Command<'static> = Command { code: 0, takes: 0, says: &[], is_addressed: false };

impl<'a> Commands<'a> {
    /// None is that there are more than a [`Chip`] has.
    pub fn new(commands: &[Command<'a>]) -> Option<Self> {
        let mut all = [NOTHING; Chip::COMMANDS];
        all.get_mut(..commands.len())?.copy_from_slice(commands);
        Some(Self { all, count: commands.len() })
    }

    pub fn as_slice(&self) -> &[Command<'a>] {
        &self.all[..self.count]
    }
}

impl<'a> Crosses<'a> for Commands<'a> {
    fn write(&self, to: &mut Writer<'_>) {
        to.many(self.as_slice(), Chip::COMMANDS);
    }

    fn read(from: &mut Reader<'a>) -> Result<Self, Bad> {
        let mut all = [NOTHING; Chip::COMMANDS];
        let count = from.many(&mut all)?.len();
        Ok(Self { all, count })
    }
}

crosses_as!(WireUse<'a> {
    0 => Open(pin),
    1 => Talk { how, write, read },
    2 => Bit { bit, speed },
    3 => Next { which, after },
    4 => Be { pin, number, knows_overdrive, commands },
    5 => Answer { code, says },
});

crosses_whole!(WireTalk { speed, has_reset, pause });

crosses_as!(Speed { 0 => Regular, 1 => Overdrive, 2 => Tm01x });

crosses_as!(Which { 0 => All, 1 => Family(family), 2 => Alarmed });

crosses_whole!(Command<'a> { code, takes, says, is_addressed });
