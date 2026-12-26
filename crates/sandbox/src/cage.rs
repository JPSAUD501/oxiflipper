// SPDX-License-Identifier: GPL-3.0-only

use core::{future::Future, ops::Range};

use crate::{
    cover::{REGIONS, Region, cover},
    fault::Fault,
};

/// Where an app runs. `firmware` has the one of the chip, and a test one of its own.
///
/// It runs only while somebody waits for it here. When that is dropped halfway the app never runs again.
pub trait Cage {
    /// The memory that the app and the firmware both use. The app writes there whatever it likes, so it is copied before
    /// anyone looks at it.
    fn desk(&mut self) -> &mut [u8];

    /// The app gets something new to do, which has this length, and all the time that an event may take.
    fn call(&mut self, length: usize) -> impl Future<Output = Left>;

    /// The app gets what it asked for, and only the time that is left.
    fn go_on(&mut self, length: usize) -> impl Future<Output = Left>;
}

/// How an app came out.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Left {
    /// With these registers. It waits to go on.
    Called {
        number: u32,
        length: u32,
    },
    Broke(Fault),
    /// It took too long, and was stopped wherever it was.
    Hung,
}

/// Where the parts of an app are, in bytes from its start.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Placed {
    /// Where it begins, with the lowest bit set, as an address of Thumb code has it.
    pub entry: u32,
    pub code: Range<u32>,
    /// All that it may write, with the next two in it.
    pub data: Range<u32>,
    pub stack: Range<u32>,
    pub desk: Range<u32>,
}

/// What an app may do with a piece of its memory. Nothing is ever both.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Access {
    /// It runs and reads it.
    Code,
    /// It reads and writes it.
    Data,
}

impl Placed {
    /// The memory protection for an app that starts at this address. None when it cannot be exact there.
    pub fn regions(&self, base: u32) -> Option<[Option<(Region, Access)>; 2 * REGIONS]> {
        let place = |piece: &Range<u32>| cover(base.checked_add(piece.start)?..base.checked_add(piece.end)?);
        let (code, data) = (place(&self.code)?, place(&self.data)?);
        let code = code.map(|region| region.map(|region| (region, Access::Code)));
        let data = data.map(|region| region.map(|region| (region, Access::Data)));
        let mut both = code.into_iter().chain(data);
        Some(core::array::from_fn(|_| both.next().flatten()))
    }
}
