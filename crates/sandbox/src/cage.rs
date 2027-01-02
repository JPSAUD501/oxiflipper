// SPDX-License-Identifier: GPL-3.0-only

use core::{future::Future, ops::Range};

use oxiflipper_stays::Stays;

use crate::{
    cover::{Access, REGIONS, Region, cover},
    fault::Fault,
};

/// Where an app runs. `firmware` has the one of the chip, and a test one of its own.
///
/// It runs only while somebody waits for it here. When that is dropped halfway the app never runs again.
pub trait Cage {
    /// The memory that the app and the firmware both use. The app writes there whatever it likes, so it is copied before
    /// anyone looks at it.
    fn desk(&mut self) -> &mut [u8];

    /// The app goes on with this, which has this length.
    fn run(&mut self, with: Gets, length: usize) -> impl Future<Output = Left>;
}

/// What an app gets.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Gets {
    /// Something new to do, and all the time that an event may take.
    Event,
    /// What it asked for, and only the time that is left.
    Answer,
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
#[derive(Clone, PartialEq, Eq, Debug, Stays)]
pub struct Placed {
    /// Where it begins, with the lowest bit set, as an address of Thumb code has it.
    pub entry: u32,
    /// The data lies over the end of it, and what both have is data.
    pub code: Range<u32>,
    /// All that it may write, with the next two in it.
    pub data: Range<u32>,
    pub stack: Range<u32>,
    pub desk: Range<u32>,
}

impl Placed {
    /// The memory protection for an app that starts at this address. Where two have the same byte, the later one counts.
    /// None when it cannot be exact there.
    pub fn regions(&self, base: u32) -> Option<[Region; 2 * REGIONS]> {
        let mut regions = [Region::NOTHING; 2 * REGIONS];
        let (code, data) = regions.split_first_chunk_mut()?;
        for (piece, access, regions) in
            [(&self.code, Access::Code, code), (&self.data, Access::Data, data.first_chunk_mut()?)]
        {
            cover(base.checked_add(piece.start)?..base.checked_add(piece.end)?, access, regions)?;
        }
        Some(regions)
    }
}
