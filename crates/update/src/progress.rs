// SPDX-License-Identifier: GPL-3.0-only

use crate::{Checked, Step};

/// Reading all of a package, in percent of the whole update. With files for the card or without them it is about a fifth.
const CHECK: u32 = 20;

// How long the rest takes, in milliseconds. Assumed: an erase of 22 ms and 82 µs for each piece are in the datasheet of
// the chip, and nobody measured a card.
pub const SAVE: u32 = 500;
pub const WRITE_PAGE: u32 = 65;
pub const COMPARE_PAGE: u32 = 6;
pub const PUT_KILOBYTE: u32 = 4;

/// How much this is of all of it, in percent. A division of 64 bits would take a kilobyte of the updater, so both numbers
/// lose the bits that no percent depends on.
pub(crate) fn percent(done: u64, all: u64) -> u8 {
    const BITS: u32 = 24;
    let shift = (u64::BITS - all.leading_zeros()).saturating_sub(BITS);
    let (done, all) = ((done.min(all) >> shift) as u32, (all >> shift) as u32);
    (done * 100 / all.max(1)) as u8
}

/// Tells which step runs, and how much of the whole update is done. That never goes back, also when a step begins again
/// with another package.
pub(crate) struct Teller<'t> {
    tell: &'t mut dyn FnMut(Step, u8),
    write: u32,
    compare: u32,
    files: u32,
    done: u8,
}

impl<'t> Teller<'t> {
    pub fn new(tell: &'t mut dyn FnMut(Step, u8)) -> Self {
        Self { tell, write: 0, compare: 0, files: 0, done: 0 }
    }

    /// Nobody knows before the check how much there is to do after it.
    pub fn weigh(&mut self, package: &Checked, is_written: bool) {
        let pages = package.image.filter(|_| !is_written).map_or(0, |image| u32::from(image.end()));
        // Files of more than 1 GB would only make the numbers too large.
        let kilobytes = package.room.div_ceil(1024).min(1 << 20) as u32;
        (self.write, self.compare) = (pages * WRITE_PAGE, pages * COMPARE_PAGE);
        self.files = if package.is_ours { kilobytes * PUT_KILOBYTE } else { 0 };
    }

    /// `percent` is how much of the step is done. The files of the version before go while the new ones are put in, so
    /// both steps count as one.
    pub fn say(&mut self, step: Step, percent: u8) {
        let percent = u32::from(percent.min(100));
        let (before, takes) = match step {
            Step::Package | Step::Check | Step::Bluetooth | Step::Options | Step::Restore => (0, 0),
            Step::Save => (0, SAVE),
            Step::Write => (SAVE, self.write),
            Step::Compare => (SAVE + self.write, self.compare),
            Step::Clean | Step::Files => (SAVE + self.write + self.compare, self.files),
        };
        let now = match step {
            Step::Package | Step::Bluetooth | Step::Options | Step::Restore => 0,
            Step::Check => CHECK * percent / 100,
            _ => {
                let all = SAVE + self.write + self.compare + self.files;
                CHECK + (100 - CHECK) * (before + takes / 100 * percent) / all
            }
        };
        self.done = self.done.max(now as u8);
        (self.tell)(step, self.done);
    }
}
