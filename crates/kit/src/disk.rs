// SPDX-License-Identifier: GPL-3.0-only

use core::ops::Range;

use oxiflipper_design::Line;
use oxiflipper_storage::{BLOCK, Blank, is_draft};

use crate::{Files, Trouble, free_file};

const DRAFT: &str = ".oxiflip-disk.part";
const _: () = assert!(is_draft(DRAFT));

/// Makes the image of an empty disk, for a computer that gets it through the cable. It goes in pieces, as [`Copying`]
/// does.
///
/// Until it is ready it is a hidden file in the folder of the app, so an image that is there is one that a computer can
/// open.
///
/// [`Copying`]: crate::Copying
#[derive(Clone, Debug)]
pub struct NewDisk {
    blank: Blank,
    size: u32,
    name: Line,
    /// What it is called until then, once there is one.
    draft: Option<Line>,
    /// How long that one is.
    length: u32,
    /// How many of its blocks have what an empty disk has in them.
    done: usize,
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
        Some(Self {
            blank,
            size: count * BLOCK as u32,
            name: Line::whole(name)?,
            draft: None,
            length: 0,
            done: 0,
            is_over: false,
        })
    }

    /// Does the next piece, and says whether there is more to do. The first one refuses a name that is taken. After a
    /// trouble, another call tries the same again.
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
            let draft = free_file(files, "", DRAFT)?;
            files.add(draft.as_str(), &[])?;
            self.draft = Some(draft);
            return Ok(true);
        };
        if self.length < self.size {
            self.length = files.lengthen(draft.as_str(), self.size)?;
            return Ok(true);
        }
        let Some((block, bytes)) = self.blank.blocks().nth(self.done) else {
            files.rename(draft.as_str(), self.name.as_str())?;
            self.is_over = true;
            return Ok(false);
        };
        files.write(draft.as_str(), block * BLOCK as u32, &bytes)?;
        self.done += 1;
        Ok(true)
    }

    /// How far it is. Nearly all of the time goes into the room that it takes.
    pub fn percent(&self) -> u8 {
        if self.is_over { 100 } else { (u64::from(self.length) * 99 / u64::from(self.size)) as u8 }
    }

    /// Takes away what there is of it, for when the person stops it before the last piece.
    pub fn stop(self, files: &mut dyn Files) -> Result<(), Trouble> {
        match self.draft {
            Some(draft) if !self.is_over => files.delete(draft.as_str()),
            _ => Ok(()),
        }
    }
}
