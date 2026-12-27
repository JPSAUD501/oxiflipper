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
//!
//! There are two readers. The one for files with types is larger, so how large the place is depends on the first file. A
//! script without types can still load a file that has some: the place always has room for that reader too, which then has
//! less to work in.
//!
//! Some of what a script can use is [code of its own](Engine::bring), which stands with the modules of the script.

use core::alloc::Layout;

use oxiflipper_firmware_modules::{
    entry::Brings,
    script::{self, Opened},
};
use oxiflipper_modules::{ALIGN, Bytes, Manifest, Refusal, read};
use oxiflipper_script::{Classes, Code, Fault, FileDoor, Language, Loaded, Object, Part, ScriptDoor, shrink};

use crate::arena::{Arena, Block};

const RUNNER: &str = "script_runner";

/// What a reader has to work in, for files in the language of the script: enough for one of 98 KB with 1,000 names.
const SCRATCH: usize = 16 * 1024;
/// The least that the other one has, which is enough for most files.
const LEAST_SCRATCH: usize = 4 * 1024;

/// The module that reads files in a language.
pub const fn reader_for(language: Language) -> &'static str {
    match language {
        Language::JavaScript => "script_reader_js",
        Language::TypeScript => "script_reader_ts",
    }
}

/// The memory of one script, and the place for the half of the engine that has its turn.
pub struct Engine<'a> {
    manifest: &'static Manifest,
    block: Block<'a>,
    place: Block<'a>,
    loaded: Loaded,
    /// Where that code is.
    codes: [Option<Block<'a>>; Code::COUNT],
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
    loaded: Loaded,
}

impl<'a> Engine<'a> {
    /// Takes the widest gap, whole, for a script whose first file is in this language. None when the halves leave nothing of
    /// it for a script, or are not there.
    pub fn take(arena: &'a Arena, manifest: &'static Manifest, language: Language) -> Option<Self> {
        let mut place = manifest.find(RUNNER)?.room();
        for other in [Language::JavaScript, Language::TypeScript] {
            let scratch = if other == language { SCRATCH } else { LEAST_SCRATCH };
            place = place.max(manifest.find(reader_for(other))?.room() + scratch);
        }
        let place = place.next_multiple_of(ALIGN);
        let left = arena.widest().checked_sub(place).filter(|left| *left > 0)?;
        let take = |size| arena.block(Layout::from_size_align(size, ALIGN).ok()?);
        let (block, place) = (take(left / ALIGN * ALIGN)?, take(place)?);
        Some(Self { manifest, block, place, loaded: Loaded::NONE, codes: [const { None }; Code::COUNT] })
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

    /// Puts the half that reads files in this language in its place, from [its module](reader_for). If that fails, the
    /// script is as it was.
    pub async fn reader<B: Bytes>(
        &mut self,
        language: Language,
        file: &mut B,
    ) -> Result<Reader<'_>, Refusal<B::Error>> {
        let (head, scratch) = self.place.load(self.manifest, reader_for(language), file).await?;
        let Brings::Reader(half) = head.brings else { return Err(Refusal::Unknown) };
        Ok(Reader { half, block: self.block.bytes(), scratch })
    }

    /// Puts the half that runs in its place. If that fails, the script is as it was.
    pub async fn runner<B: Bytes>(&mut self, file: &mut B) -> Result<Runner<'_>, Refusal<B::Error>> {
        let (head, _) = self.place.load(self.manifest, RUNNER, file).await?;
        let Brings::Runner(half) = head.brings else { return Err(Refusal::Unknown) };
        Ok(Runner { half, block: self.block.bytes(), loaded: self.loaded })
    }

    /// Loads the code that the script needs, and keeps it. When there is no gap for it, the block gets smaller by so much.
    /// If this fails, the script is as it was, and cannot go on.
    pub async fn bring<B: Bytes>(&mut self, code: Code, file: &mut B) -> Result<(), Refusal<B::Error>> {
        let room = self.manifest.find(code.module()).ok_or(Refusal::Unknown)?.room().next_multiple_of(ALIGN);
        let layout = Layout::from_size_align(room, ALIGN).map_err(|_| Refusal::NoRoom)?;
        let arena = self.place.arena();
        if arena.widest() < room {
            let left = self.size().saturating_sub(room);
            self.shrink(left);
        }
        let mut block = arena.block(layout).ok_or(Refusal::NoRoom)?;
        let (head, _) = block.load(self.manifest, code.module(), file).await?;
        match (code, head.brings) {
            (Code::Expressions, Brings::Natives(brought)) => self.loaded.expressions = Some(brought),
            (Code::Tables, Brings::Natives(brought)) => self.loaded.tables = Some(brought),
            (Code::Seldom, Brings::Natives(brought)) => self.loaded.seldom = Some(brought),
            (Code::Curves, Brings::Curves(brought)) => self.loaded.curves = Some(brought),
            _ => return Err(Refusal::Unknown),
        }
        self.codes[code as usize] = Some(block);
        Ok(())
    }
}

/// Puts a part of the library into a script that [needs](oxiflipper_script::Event::Needs) it, from the module of that name.
/// It says whether it is there. If not, the script has to run first, which makes room.
pub async fn bring_part<B: Bytes>(
    manifest: &Manifest,
    script: &mut dyn ScriptDoor,
    part: Part,
    file: &mut B,
) -> Result<bool, Refusal<B::Error>> {
    let listed = manifest.find(part.file()).ok_or(Refusal::Unknown)?;
    let Some(place) = script.room_for_part(listed.room()).map_err(|_| Refusal::NoRoom)? else { return Ok(false) };
    // It has no address in it, so it is all the same where it is.
    read(manifest, listed, file, place, 0).await?;
    script.start_part(part);
    Ok(true)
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
        // Whatever they knew, only the code of this engine is there for as long as the script runs.
        classes.bring(self.loaded);
        // SAFETY: as in `Reader::open`.
        unsafe { self.half.open(self.block, classes) }
    }
}
