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
//! What a script asks for is [code of its own](Machine::bring), which stays beside the script until that is over.

use core::{alloc::Layout, ptr::NonNull};

use oxiflipper_area_scripts::engine::{Chore, Chores, Extra, Library, Machine, Modules, Reads, Runs};
use oxiflipper_firmware_script::{Brings, Head};
use oxiflipper_modules::{ALIGN, Bytes, Listed, Manifest, Refusal, read};
use oxiflipper_ports::{Stand, Stopped};
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_script::{Classes, Code, Language, Loaded, Object, Part, shrink};

use crate::{
    arena::{Arena, Block, Noted},
    loader::{panicked, read_code},
    stand::Stack,
};

const RUNNER: &str = "script_runner";

/// What a reader has to work in, for files in the language of the script: enough for one of 98 KB with 1,000 names.
const SCRATCH: usize = 16 * 1024;
/// The least that the other one has, which is enough for most files.
const LEAST_SCRATCH: usize = 4 * 1024;

/// The words of the stack for a chore, which is behind its code.
const CHORE: usize = 2 * 1024;

/// How many files with code a script can have beside the engine.
const EXTRAS: usize = 16;

/// Where the files of the engine and of its library are.
#[allow(async_fn_in_trait, reason = "the device has one core and one executor, so no future is ever sent")]
pub trait Shelf {
    type File: Bytes;

    async fn open(&self, listed: &'static Listed) -> Result<Self::File, ProblemCode>;
}

/// The module that reads files in a language.
const fn reader_for(language: Language) -> &'static str {
    match language {
        Language::JavaScript => "script_reader_js",
        Language::TypeScript => "script_reader_ts",
    }
}

/// The engine, and the script that it has, if there is one.
pub struct InArena<F> {
    arena: &'static Arena,
    files: Files<F>,
    memory: Option<Memory>,
    /// What came for the script. It is all code of `memory`.
    loaded: Loaded,
    kit: Modules,
}

struct Files<F> {
    manifest: &'static Manifest,
    shelf: F,
}

/// The memory of one script, and the place for the half of the engine that has its turn.
struct Memory {
    block: Block<'static>,
    /// The half that is in the place. What is behind it is for the half to work in.
    half: Option<(&'static str, Noted)>,
    place: Block<'static>,
    extras: [Option<(Extra, Noted, Block<'static>)>; EXTRAS],
}

fn problem<E>(refusal: Refusal<E>) -> ProblemCode {
    match refusal {
        Refusal::NoRoom => ProblemCode::Full,
        Refusal::Unknown => ProblemCode::NotFound,
        Refusal::OtherBuild(_) | Refusal::Cut | Refusal::Changed => ProblemCode::Damaged,
        Refusal::Unread(_) => ProblemCode::NoCard,
    }
}

const fn stopped(_: Stopped) -> ProblemCode {
    ProblemCode::Busy
}

impl<F: Shelf> Files<F> {
    fn find(&self, name: &str) -> Result<&'static Listed, ProblemCode> {
        let mut all = self.manifest.modules.iter();
        all.find(|module| module.name.strip_suffix(".mod") == Some(name)).ok_or(ProblemCode::NotFound)
    }

    /// Reads a module of this build into a block that somebody has, and keeps. What was there before is gone, also when the
    /// file is refused. It gives what says in a crash that the module is there.
    #[inline(never)]
    fn load(&self, here: Stand<'_>, listed: &'static Listed, place: &mut Block<'_>) -> Result<Noted, ProblemCode> {
        let start = place.start();
        let into = place.bytes().get_mut(..listed.room()).ok_or(ProblemCode::Full)?;
        here.wait(async {
            let mut file = self.shelf.open(listed).await?;
            read_code(self.manifest, listed, &mut file, into, start).await.map_err(problem)
        })
        .map_err(stopped)??;
        // SAFETY: the module is there now.
        unsafe { head(place) }.tell_panics_to(panicked);
        Ok(Noted::new(listed, start.addr().get() as u32))
    }
}

/// # Safety
///
/// A module was loaded at the start of this block.
unsafe fn head<'b>(block: &'b mut Block<'_>) -> &'b Head {
    // SAFETY: these are the bytes that `cargo modules` made for this firmware from the same sources, and what it puts first
    // is a `Head`. A block starts at a multiple of `ALIGN`, and it is borrowed for as long as the head.
    unsafe { NonNull::from(block.bytes()).cast::<Head>().as_ref() }
}

impl Memory {
    /// Takes the widest gap, whole, for a script whose first file is in this language. It fails when the halves leave
    /// nothing of it for a script.
    fn take<F: Shelf>(arena: &'static Arena, files: &Files<F>, language: Language) -> Result<Self, ProblemCode> {
        let mut place = files.find(RUNNER)?.room();
        for other in [Language::JavaScript, Language::TypeScript] {
            let scratch = if other == language { SCRATCH } else { LEAST_SCRATCH };
            place = place.max(files.find(reader_for(other))?.room() + scratch);
        }
        let place = place.next_multiple_of(ALIGN);
        let left = arena.widest().checked_sub(place).filter(|left| *left > 0).ok_or(ProblemCode::Full)?;
        let take = |size| arena.block(Layout::from_size_align(size, ALIGN).ok()?).ok_or(ProblemCode::Full).ok();
        let (Some(block), Some(place)) = (take(left / ALIGN * ALIGN), take(place)) else {
            return Err(ProblemCode::Full);
        };
        Ok(Self { block, half: None, place, extras: [const { None }; EXTRAS] })
    }

    /// Takes the end of its block from the script, which is a gap for something else after this. It says whether it did:
    /// what the script holds has to fit into so many bytes.
    fn shrink(&mut self, size: usize) -> bool {
        let size = size.next_multiple_of(ALIGN);
        let is_smaller = shrink(self.block.bytes(), size);
        if is_smaller {
            self.block.shrink(size);
        }
        is_smaller
    }

    /// Puts this half in its place, if it is not there. If that fails, the script is as it was.
    fn has<F: Shelf>(&mut self, here: Stand<'_>, files: &Files<F>, name: &'static str) -> Result<usize, ProblemCode> {
        let listed = files.find(name)?;
        if self.half.as_ref().is_none_or(|half| half.0 != name) {
            self.half = None;
            self.half = Some((name, files.load(here, listed, &mut self.place)?));
        }
        Ok(listed.room())
    }

    /// A block for this, for which that of the script gets smaller when there is no gap. It keeps so many bytes at least.
    fn gap(&mut self, arena: &'static Arena, room: usize, least: usize) -> Option<Block<'static>> {
        if arena.widest() < room {
            let left = self.block.bytes().len().checked_sub(room).filter(|left| *left >= least)?;
            self.shrink(left);
        }
        arena.block(Layout::from_size_align(room, ALIGN).ok()?)
    }

    /// The half that is there, for as long as it is borrowed.
    fn reads(&mut self, room: usize) -> Option<(oxiflipper_firmware_script::Reader, &mut [u8], &mut [u8])> {
        // SAFETY: whoever calls this put it there.
        let Brings::Reader(half) = unsafe { head(&mut self.place) }.brings else { return None };
        Some((half, self.block.bytes(), self.place.bytes().get_mut(room..)?))
    }
}

impl<F: Shelf> Library for &Files<F> {
    fn size(&self, part: Part) -> Option<usize> {
        self.find(part.file()).ok().map(Listed::room)
    }

    fn read(&mut self, here: Stand<'_>, part: Part, into: &mut [u8]) -> Result<(), ProblemCode> {
        let listed = self.find(part.file())?;
        here.wait(async {
            let mut file = self.shelf.open(listed).await?;
            // It has no address in it, so it is all the same where it is.
            read(self.manifest, listed, &mut file, into, 0).await.map_err(problem)
        })
        .map_err(stopped)?
    }
}

impl<F: Shelf> InArena<F> {
    pub const fn new(arena: &'static Arena, manifest: &'static Manifest, shelf: F) -> Self {
        Self { arena, files: Files { manifest, shelf }, memory: None, loaded: Loaded::NONE, kit: Modules::NONE }
    }
}

impl<F: Shelf> Machine for InArena<F> {
    fn begin(&mut self, here: Stand<'_>, language: Language) -> Result<(), ProblemCode> {
        self.free();
        let memory = self.memory.insert(Memory::take(self.arena, &self.files, language)?);
        let room = memory.has(here, &self.files, reader_for(language))?;
        let (half, block, _) = memory.reads(room).ok_or(ProblemCode::Failed)?;
        // SAFETY: the half stays in its place for as long as this borrows it.
        unsafe { half.prepare(block) }.map_err(|_| ProblemCode::Failed)
    }

    fn take(&mut self, language: Language, size: usize) -> Result<&mut [u8], ProblemCode> {
        self.free();
        let memory = self.memory.insert(Memory::take(self.arena, &self.files, language)?);
        if !memory.shrink(size) {
            return Err(ProblemCode::Full);
        }
        Ok(memory.block.bytes())
    }

    fn read(
        &mut self,
        here: Stand<'_>,
        name: &[u8],
        language: Language,
        names: Option<Object>,
        with: Reads<'_>,
    ) -> Result<(), ProblemCode> {
        let memory = self.memory.as_mut().ok_or(ProblemCode::Failed)?;
        let room = memory.has(here, &self.files, reader_for(language))?;
        let (half, block, scratch) = memory.reads(room).ok_or(ProblemCode::Failed)?;
        // SAFETY: as in `begin`, and the file is closed at the end of this.
        let mut opened = unsafe { half.open(block, name, scratch, names) }.ok_or(ProblemCode::Failed)?;
        with(opened.door());
        Ok(())
    }

    fn run(&mut self, here: Stand<'_>, classes: &Classes, with: Runs<'_>) -> Result<(), ProblemCode> {
        let memory = self.memory.as_mut().ok_or(ProblemCode::Failed)?;
        memory.has(here, &self.files, RUNNER)?;
        // Whatever they knew, only the code that is here now is there for as long as the script runs.
        classes.bring(self.loaded);
        self.kit.register(classes);
        // SAFETY: it was just put there.
        let Brings::Runner(half) = unsafe { head(&mut memory.place) }.brings else { return Err(ProblemCode::Failed) };
        // SAFETY: as in `begin`, and the script is put down at the end of this.
        let mut opened = unsafe { half.open(memory.block.bytes(), classes) }.ok_or(ProblemCode::Failed)?;
        with(opened.door(), &mut &self.files, &self.kit);
        Ok(())
    }

    #[inline(never)]
    fn does(&mut self, here: Stand<'_>, chore: Chore, with: Chores<'_>) -> Result<(), ProblemCode> {
        let memory = self.memory.as_mut().ok_or(ProblemCode::Failed)?;
        let room = memory.has(here, &self.files, chore.module())?;
        // SAFETY: it was just put there, and is there for as long as this runs.
        let Brings::Chore(does) = unsafe { head(&mut memory.place) }.brings else { return Err(ProblemCode::Failed) };
        let rest = memory.place.bytes().get_mut(room..).unwrap_or_default();
        let stack = Stack::<CHORE>::place(rest).ok_or(ProblemCode::Full)?;
        // It hears by itself when it is time to stop, and has to come to its end then.
        here.end(stack.run(|inner| with(does, Stand::new(inner, here.stop())))).map_err(stopped)
    }

    fn bring(&mut self, here: Stand<'_>, extra: Extra) -> Result<(), ProblemCode> {
        let listed = self.files.find(extra.module())?;
        let memory = self.memory.as_mut().ok_or(ProblemCode::Failed)?;
        let room = listed.room().next_multiple_of(ALIGN);
        let other = extra.in_place_of().filter(|other| memory.extras.iter().flatten().any(|one| one.0 == *other));
        // What it holds may fit into very little, and then it has no room to go on. So as long as there is another way, it
        // gives half of its memory at most.
        let least = if other.is_some() { memory.block.bytes().len() / 2 } else { 0 };
        let mut block = memory.gap(self.arena, room, least);
        if let (None, Some(other)) = (&block, other) {
            match other {
                Extra::Device(which) => self.kit.drop(which),
                _ => self.kit.folders = None,
            }
            // Nobody finds it any more, because the script only runs again with what is in the kit then.
            memory
                .extras
                .iter_mut()
                .filter(|one| one.as_ref().is_some_and(|one| one.0 == other))
                .for_each(|one| *one = None);
            block = memory.gap(self.arena, room, 0);
        }
        let mut block = block.ok_or(ProblemCode::Full)?;
        let place = memory.extras.iter_mut().find(|one| one.is_none()).ok_or(ProblemCode::Full)?;
        let noted = self.files.load(here, listed, &mut block)?;
        // SAFETY: it was just put there.
        match (extra, unsafe { head(&mut block) }.brings) {
            (Extra::Code(Code::Expressions), Brings::Natives(brought)) => self.loaded.expressions = Some(brought),
            (Extra::Code(Code::Tables), Brings::Natives(brought)) => self.loaded.tables = Some(brought),
            (Extra::Code(Code::Seldom), Brings::Natives(brought)) => self.loaded.seldom = Some(brought),
            (Extra::Code(Code::Curves), Brings::Curves(brought)) => {
                (self.loaded.curves, self.kit.curves) = (Some(brought), Some(brought));
            }
            (Extra::Device(which), Brings::Device(brought)) => self.kit.put(which, brought),
            (Extra::Folders, Brings::Folders(brought)) => self.kit.folders = Some(brought),
            _ => return Err(ProblemCode::Failed),
        }
        *place = Some((extra, noted, block));
        Ok(())
    }

    fn kit(&self) -> &Modules {
        &self.kit
    }

    fn block(&mut self) -> &mut [u8] {
        self.memory.as_mut().map(|memory| memory.block.bytes()).unwrap_or_default()
    }

    fn free(&mut self) {
        (self.loaded, self.kit) = (Loaded::NONE, Modules::NONE);
        self.memory = None;
    }
}
