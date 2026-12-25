// SPDX-License-Identifier: GPL-3.0-only

//! The script engine in the arena.
//!
//! ```text
//! | what was there | block of the script ............ | reader, and what it works in |    while files are read
//! | what was there | block | modules of the script .. | runner                       |    while it runs
//! ```
//!
//! The larger half of the engine is most of the memory. If each were loaded where there is room, there would be two gaps
//! after the first one went, and none large enough for the other. So the place for a half is taken once and stays, and so
//! is the block, which gets smaller when it is known what else the script needs.

use core::alloc::Layout;

use oxiflipper_firmware_modules::{
    entry::Brings,
    script::{self, Opened},
};
use oxiflipper_modules::{ALIGN, Bytes, Manifest, Refusal};
use oxiflipper_script::{Classes, Fault, FileDoor, Object, ScriptDoor, shrink};

use crate::arena::{Arena, Block};

const READER: &str = "script_reader";
const RUNNER: &str = "script_runner";

/// What the reader has to work in at least: enough for a file of 98 KB with 1,000 names.
const SCRATCH: usize = 16 * 1024;

/// The memory of one script, and the place for the half of the engine that has its turn.
pub struct Engine<'a> {
    manifest: &'static Manifest,
    block: Block<'a>,
    place: Block<'a>,
}

/// The half that reads files. It goes when this is dropped, and what it read is in the block.
pub struct Reader<'e> {
    half: script::Reader,
    block: &'e mut [u8],
    scratch: &'e mut [u8],
}

/// The half that runs them.
pub struct Runner<'e> {
    half: script::Runner,
    block: &'e mut [u8],
}

impl<'a> Engine<'a> {
    /// Takes the widest gap, whole. None when the two halves leave nothing of it for a script, or are not there.
    pub fn take(arena: &'a Arena, manifest: &'static Manifest) -> Option<Self> {
        let [reader, runner] = [READER, RUNNER].map(|name| manifest.find(name).map(|listed| listed.room()));
        let place = (reader? + SCRATCH).max(runner?).next_multiple_of(ALIGN);
        let left = arena.widest().checked_sub(place).filter(|left| *left > 0)?;
        let take = |size| arena.block(Layout::from_size_align(size, ALIGN).ok()?);
        Some(Self { manifest, block: take(left / ALIGN * ALIGN)?, place: take(place)? })
    }

    /// The bytes that the script has.
    pub fn size(&mut self) -> usize {
        self.block.bytes().len()
    }

    /// Takes the end of its block from the script, which is a gap for something else after this. It says whether it did:
    /// what the script holds has to fit into so many bytes.
    pub fn shrink(&mut self, size: usize) -> bool {
        let size = size.next_multiple_of(ALIGN);
        let is_smaller = shrink(self.block.bytes(), size);
        if is_smaller {
            self.block.shrink(size);
        }
        is_smaller
    }

    /// Puts the half that reads in its place. If that fails, the script is as it was.
    pub async fn reader<B: Bytes>(&mut self, file: &mut B) -> Result<Reader<'_>, Refusal<B::Error>> {
        let (head, scratch) = self.place.load(self.manifest, READER, file).await?;
        let Brings::Reader(half) = head.brings else { return Err(Refusal::Unknown) };
        Ok(Reader { half, block: self.block.bytes(), scratch })
    }

    /// Puts the half that runs in its place. If that fails, the script is as it was.
    pub async fn runner<B: Bytes>(&mut self, file: &mut B) -> Result<Runner<'_>, Refusal<B::Error>> {
        let (head, _) = self.place.load(self.manifest, RUNNER, file).await?;
        let Brings::Runner(half) = head.brings else { return Err(Refusal::Unknown) };
        Ok(Runner { half, block: self.block.bytes() })
    }
}

impl Reader<'_> {
    /// Makes the block a new script, which has no file yet.
    pub fn prepare(&mut self) -> Result<(), Fault> {
        // SAFETY: the half stays in its place for as long as this borrows it.
        unsafe { self.half.prepare(self.block) }
    }

    /// Starts to read a file: see [`File::open`](oxiflipper_script::File::open). Dropping what it gives closes the file.
    pub fn open(&mut self, name: &[u8], names: Option<Object>) -> Option<Opened<'_, dyn FileDoor + '_>> {
        // SAFETY: the same, and what was opened before borrowed this too.
        unsafe { self.half.open(self.block, name, self.scratch, names) }
    }
}

impl Runner<'_> {
    /// Goes on with the script. Dropping what this gives puts it down. The classes are the ones that it had, in the same
    /// order. None when the block has no script.
    pub fn resume<'r>(&'r mut self, classes: &'r Classes) -> Option<Opened<'r, dyn ScriptDoor + 'r>> {
        // SAFETY: as in `Reader::open`.
        unsafe { self.half.open(self.block, classes) }
    }
}
