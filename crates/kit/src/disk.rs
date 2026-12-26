// SPDX-License-Identifier: GPL-3.0-only

use core::ops::Range;

use oxiflipper_design::Line;
use oxiflipper_storage::{BLOCK, Blank};

use crate::{Files, Trouble, folders::above, free_file};

/// How many blocks of a disk are written in one piece.
const PIECE: u32 = 8;

/// Makes the image of an empty disk, for a computer that gets it through the cable. It goes in pieces, as [`Copying`]
/// does.
///
/// Until it is ready the file has another name, so an image that is there is one that a computer can open.
///
/// [`Copying`]: crate::Copying
#[derive(Clone, Debug)]
pub struct NewDisk {
    blank: Blank,
    size: u32,
    name: Line,
    /// What it is called until then, once there is one.
    draft: Option<Line>,
    done: u32,
    is_over: bool,
}

impl NewDisk {
    /// How large it can be, in bytes.
    pub const SIZES: Range<u32> = Blank::LEAST * BLOCK as u32..u32::MAX;

    /// `size` is in bytes, and what is more than a multiple of 512 is left out. `label` is what the computer calls the
    /// disk, in at most 11 letters, or nothing. `serial` is any number that another disk is not likely to have.
    ///
    /// None is a size that is not one of [`NewDisk::SIZES`], or a name or a label that cannot be.
    pub fn new(name: &str, size: u32, label: &str, serial: u32) -> Option<Self> {
        let count = size / BLOCK as u32;
        let blank = Blank::new(count, label, serial).ok()?;
        Some(Self { blank, size: count * BLOCK as u32, name: Line::whole(name)?, draft: None, done: 0, is_over: false })
    }

    /// Does the next piece, and says whether there is more to do. The first one makes the file, which takes as long as
    /// [`Files::make`] does, and refuses a name that is taken. After a trouble, another call tries the same again.
    pub fn step(&mut self, files: &mut dyn Files) -> Result<bool, Trouble> {
        if self.is_over {
            return Ok(false);
        }
        let Some(draft) = &self.draft else {
            match files.size(self.name.as_str()) {
                Err(Trouble::Gone) => {}
                Err(trouble) => return Err(trouble),
                Ok(_) => return Err(Trouble::Taken),
            }
            let draft = free_file(files, above(self.name.as_str()).as_str(), "new disk.part")?;
            files.make(draft.as_str(), self.size)?;
            self.draft = Some(draft);
            return Ok(true);
        };
        let count = self.blank.count();
        if self.done == count {
            files.rename(draft.as_str(), self.name.as_str())?;
            self.is_over = true;
            return Ok(false);
        }
        for number in self.done..count.min(self.done + PIECE) {
            let (block, bytes) = self.blank.block(number);
            files.write(draft.as_str(), block * BLOCK as u32, &bytes)?;
            self.done = number + 1;
        }
        Ok(true)
    }

    /// How far it is.
    pub fn percent(&self) -> u8 {
        (u64::from(self.done) * 100 / u64::from(self.blank.count())) as u8
    }

    /// Takes away what there is of it, for when the person stops it before the last piece.
    pub fn stop(self, files: &mut dyn Files) -> Result<(), Trouble> {
        match self.draft {
            Some(draft) if !self.is_over => files.delete(draft.as_str()),
            _ => Ok(()),
        }
    }
}
