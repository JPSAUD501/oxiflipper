// SPDX-License-Identifier: GPL-3.0-only

//! The chips on one wire, on the side of the app.

use oxiflipper_kit::{ON_BUS, OneWire, Pin, Refusal, Which, WireChip, WireTalk, ibutton::Speed};

use super::hardware::Far;
use crate::{
    Bad, Reader, Request,
    hardware::{ROW, Rest, pieces},
    one_wire::{Commands, WireUse},
};

impl Far<'_, '_> {
    fn use_wire<T>(
        &mut self,
        work: WireUse<'_>,
        hear: impl FnOnce(&mut Reader<'_>) -> Result<T, Bad>,
    ) -> Result<T, Refusal> {
        self.ask(Request::OneWire(Rest::FOLLOWS), work, hear)
    }
}

impl OneWire for Far<'_, '_> {
    fn open(&mut self, pin: Pin) -> Result<(), Refusal> {
        self.use_wire(WireUse::Open(pin), |_| Ok(()))
    }

    fn exchange(&mut self, write: &[u8], read: &mut [u8]) -> Result<(), Refusal> {
        if write.len().max(read.len()) > ON_BUS {
            return Err(Refusal::NotPossible);
        }
        self.talk(WireTalk::default(), write, read)
    }

    fn next(&mut self, after: Option<[u8; 8]>) -> Result<Option<[u8; 8]>, Refusal> {
        self.next_of(Which::All, after)
    }

    fn talk(&mut self, how: WireTalk, write: &[u8], read: &mut [u8]) -> Result<(), Refusal> {
        in_rows(how, write, read, &mut |how, write, into| {
            self.use_wire(WireUse::Talk { how, write, read: into.len() as u16 }, |answer| {
                into.copy_from_slice(answer.raw(into.len())?);
                Ok(())
            })
        })
    }

    fn bit(&mut self, bit: bool, speed: Speed) -> Result<bool, Refusal> {
        self.use_wire(WireUse::Bit { bit, speed }, |answer| answer.take())
    }

    fn next_of(&mut self, which: Which, after: Option<[u8; 8]>) -> Result<Option<[u8; 8]>, Refusal> {
        self.use_wire(WireUse::Next { which, after }, |answer| answer.take())
    }

    fn be(&mut self, pin: Pin, chip: WireChip<'_>) -> Result<(), Refusal> {
        let WireChip { number, knows_overdrive, commands } = chip;
        let commands = Commands::new(commands).ok_or(Refusal::NotPossible)?;
        self.use_wire(WireUse::Be { pin, number, knows_overdrive, commands }, |_| Ok(()))
    }

    fn answer(&mut self, code: u8, says: &[u8]) -> Result<(), Refusal> {
        self.use_wire(WireUse::Answer { code, says }, |_| Ok(()))
    }
}

/// Writes this, and reads as much as there is room for.
type Talk<'a> = dyn FnMut(WireTalk, &[u8], &mut [u8]) -> Result<(), Refusal> + 'a;

/// One talk, in requests that are no longer than a row each.
pub(super) fn in_rows(
    how: WireTalk,
    write: &[u8],
    read: &mut [u8],
    talk: &mut Talk<'_>,
) -> Result<(), Refusal> {
    let WireTalk { speed, mut has_reset, pause } = how;
    // The first pieces are out before the firmware sees the pause.
    if pause > WireTalk::LONGEST_PAUSE {
        return Err(Refusal::NotPossible);
    }
    let mut talk = |write: &[u8], pause, into: &mut [u8]| {
        talk(WireTalk { speed, has_reset: core::mem::take(&mut has_reset), pause }, write, into)
    };
    // The last piece that goes out and the first that comes back are one request, with the pause between them.
    let (first, others) = read.split_at_mut(read.len().min(ROW));
    for (write, goes_on) in pieces(write, ROW) {
        if goes_on { talk(write, 0, &mut [])? } else { talk(write, pause, first)? }
    }
    others.chunks_mut(ROW).try_for_each(|into| talk(&[], 0, into))
}
