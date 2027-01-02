// SPDX-License-Identifier: GPL-3.0-only

//! The script engine in the arena.
//!
//! ```text
//! | script ...... | its modules .. | reader, and what it works in |    while files are read
//! | script ...... | its modules .. | runner                       |    while it runs
//! ```
//!
//! The larger half of the engine is most of the memory. If each were loaded where there is room, there would be two gaps
//! after the first one went, and none large enough for the other. So all of it is one block, which a script has from its start
//! to its end, and the place for a half is the last part of it. [`Room`] says who has what of the rest.
//!
//! The place is as large as the runner, and there a reader has [little](LEAST_SCRATCH) to work in, or a little more. While
//! nothing came for the script yet, as when its first file is read, the script lends the reader what it has free.
//!
//! What a script asks for is [code of its own](Machine::bring), which stays beside the script until that is over or another
//! one needs its place.

use core::alloc::Layout;

use oxiflipper_area_scripts::engine::{CanGo, Chore, Chores, Extra, Library, Machine, Modules, Reads, Room, Runs};
use oxiflipper_firmware_script::{Brings, Head};
use oxiflipper_modules::{ALIGN, Listed, Manifest, Refusal, Source};
use oxiflipper_ports::{Stand, Stopped};
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_script::{Classes, Code, LEAST_SCRATCH, Language, Object, Part, SCRATCH, held, resize};

use crate::{
    arena::{Arena, Block, Noted},
    loader::{panicked, read_code},
    stand::Stack,
};

const RUNNER: &str = "script_runner";

/// The words of the stack for a chore, which is behind its code.
const CHORE: usize = 2 * 1024;

/// Where the files of the engine and of its library are.
pub trait Shelf {
    type Error;

    /// Opens one, and lends it to whoever reads it.
    fn open<T>(
        &self,
        here: Stand<'_>,
        listed: &'static Listed,
        reads: impl FnOnce(&mut dyn Source<Error = Self::Error>) -> T,
    ) -> Result<T, ProblemCode>;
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
    kit: Modules,
}

struct Files<F> {
    manifest: &'static Manifest,
    shelf: F,
}

/// The memory of one script, with what came for it and the half of the engine that has its turn.
struct Memory {
    block: Block<'static>,
    /// What is before the half.
    room: Room,
    /// How much of that is the script.
    script: usize,
    /// Where the place for a half is. Nothing that came for the script is behind this.
    place: usize,
    half: Option<Half>,
    /// What says in a crash which code is where.
    noted: [Option<(Extra, Noted)>; Room::MOST],
}

/// The half of the engine that is there. What is behind it is for the half to work in.
struct Half {
    name: &'static str,
    at: usize,
    _noted: Noted,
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

    /// Reads a file of this build into the first of these bytes, as if they began at this address.
    #[inline(never)]
    fn read(&self, here: Stand<'_>, listed: &'static Listed, into: &mut [u8], base: u32) -> Result<(), ProblemCode> {
        let into = into.get_mut(..listed.room()).ok_or(ProblemCode::Full)?;
        self.shelf.open(here, listed, |file| read_code(self.manifest, listed, file, into, base))?.map_err(problem)
    }

    /// The same for code, which runs there. What was there before is gone, also when the file is refused. It gives what
    /// says in a crash that the code is there.
    fn load(&self, here: Stand<'_>, listed: &'static Listed, place: &mut [u8]) -> Result<Noted, ProblemCode> {
        let base = place.as_ptr().addr() as u32;
        self.read(here, listed, place, base)?;
        // SAFETY: the code is there now.
        unsafe { head(place) }.tell_panics_to(panicked);
        Ok(Noted::new(listed, base))
    }
}

/// This is not there any more. The script only runs again with what is in the kit then.
fn forgets(kit: &mut Modules, noted: &mut [Option<(Extra, Noted)>], gone: Extra) {
    kit.drop(gone);
    noted.iter_mut().for_each(|one| _ = one.take_if(|one| one.0 == gone));
}

/// # Safety
///
/// A module was loaded at the start of these bytes, which are at a multiple of [`ALIGN`].
unsafe fn head(place: &mut [u8]) -> &Head {
    // SAFETY: these are the bytes that `cargo modules` made for this firmware from the same sources, and what it puts first
    // is a `Head`. They are borrowed for as long as the head.
    unsafe { &*place.as_ptr().cast::<Head>() }
}

impl Memory {
    /// Takes the widest gap, whole. It fails when the halves leave nothing of it for a script.
    fn take<F: Shelf>(arena: &'static Arena, files: &Files<F>) -> Result<Self, ProblemCode> {
        let mut half = files.find(RUNNER)?.room();
        for language in [Language::JavaScript, Language::TypeScript] {
            half = half.max(files.find(reader_for(language))?.room() + LEAST_SCRATCH);
        }
        let whole = arena.make_widest() / ALIGN * ALIGN;
        let place =
            whole.checked_sub(half.next_multiple_of(ALIGN)).filter(|left| *left > 0).ok_or(ProblemCode::Full)?;
        let layout = Layout::from_size_align(whole, ALIGN).map_err(|_| ProblemCode::Full)?;
        let block = arena.block(layout).ok_or(ProblemCode::Full)?;
        let noted = [const { None }; Room::MOST];
        Ok(Self { block, room: Room::new(place), script: place, place, half: None, noted })
    }

    fn script(&mut self) -> &mut [u8] {
        &mut self.block.bytes()[..self.script]
    }

    /// The script has all that is before this from now on.
    fn give(&mut self, end: usize) {
        if end != self.script && resize(self.block.bytes(), self.script, end) {
            self.script = end;
        }
        self.half.take_if(|half| half.at < end);
    }

    /// Where a half would begin that has all of this, if it may have more than its place.
    fn start_of(&mut self, half: &Listed, works_in: usize) -> usize {
        let start = self.block.bytes().len().saturating_sub(half.room() + works_in) / ALIGN * ALIGN;
        if self.room.script() < self.place { self.place } else { start.min(self.place) }
    }

    /// Puts this half there, if it is not, with so much to work in when the script can lend that. If it fails, the script is
    /// as it was. Gives the script, the half, and what that has to work in.
    fn has<F: Shelf>(
        &mut self,
        here: Stand<'_>,
        files: &Files<F>,
        name: &'static str,
        works_in: usize,
    ) -> Result<(&mut [u8], Brings, &mut [u8]), ProblemCode> {
        let listed = files.find(name)?;
        if self.half.as_ref().is_none_or(|half| half.name != name) {
            self.half = None;
            let start = self.start_of(listed, works_in);
            if self.script > start {
                self.give(start);
            }
            let at = if self.script > start { self.place } else { start };
            let noted = files.load(here, listed, &mut self.block.bytes()[at..])?;
            self.half = Some(Half { name, at, _noted: noted });
        }
        let at = self.half.as_ref().map_or(self.place, |half| half.at);
        let (before, place) = self.block.bytes().split_at_mut(at);
        let (half, rest) = place.split_at_mut(listed.room());
        // SAFETY: it is there.
        Ok((&mut before[..self.script], unsafe { head(half) }.brings, rest))
    }
}

impl<F: Shelf> Library for &Files<F> {
    fn size(&self, part: Part) -> Option<usize> {
        self.find(part.file()).ok().map(Listed::room)
    }

    fn read(&mut self, here: Stand<'_>, part: Part, into: &mut [u8]) -> Result<(), ProblemCode> {
        // It has no address in it, so it is all the same where it is.
        Files::read(self, here, self.find(part.file())?, into, 0)
    }
}

impl<F: Shelf> InArena<F> {
    pub const fn new(arena: &'static Arena, manifest: &'static Manifest, shelf: F) -> Self {
        Self { arena, files: Files { manifest, shelf }, memory: None, kit: Modules::NONE }
    }
}

impl<F: Shelf> Machine for InArena<F> {
    fn begin(&mut self, here: Stand<'_>, language: Language) -> Result<(), ProblemCode> {
        self.free();
        let memory = self.memory.insert(Memory::take(self.arena, &self.files)?);
        // Nothing of the script is there yet that would have to make room for the reader.
        memory.script = memory.start_of(self.files.find(reader_for(language))?, SCRATCH);
        let (script, Brings::Reader(half), _) = memory.has(here, &self.files, reader_for(language), SCRATCH)? else {
            return Err(ProblemCode::Failed);
        };
        // SAFETY: the half stays in its place for as long as this borrows it.
        unsafe { half.prepare(script) }.map_err(|_| ProblemCode::Failed)
    }

    fn take(&mut self, size: usize) -> Result<&mut [u8], ProblemCode> {
        self.free();
        let memory = self.memory.insert(Memory::take(self.arena, &self.files)?);
        if size > memory.script {
            return Err(ProblemCode::Full);
        }
        memory.script = size;
        Ok(memory.script())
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
        let (script, Brings::Reader(half), scratch) = memory.has(here, &self.files, reader_for(language), SCRATCH)?
        else {
            return Err(ProblemCode::Failed);
        };
        // SAFETY: as in `begin`, and the file is closed at the end of this.
        let mut opened = unsafe { half.open(script, name, scratch, names) }.ok_or(ProblemCode::Failed)?;
        with(opened.door());
        Ok(())
    }

    fn run(&mut self, here: Stand<'_>, classes: &Classes, with: Runs<'_>) -> Result<(), ProblemCode> {
        let memory = self.memory.as_mut().ok_or(ProblemCode::Failed)?;
        memory.give(memory.room.script());
        let (script, Brings::Runner(half), _) = memory.has(here, &self.files, RUNNER, 0)? else {
            return Err(ProblemCode::Failed);
        };
        // Whatever they knew, only the code that is here now is there for as long as the script runs.
        classes.bring(self.kit.loaded);
        // SAFETY: as in `begin`, and the script is put down at the end of this.
        let mut opened = unsafe { half.open(script, classes) }.ok_or(ProblemCode::Failed)?;
        with(opened.door(), &mut &self.files, &self.kit);
        Ok(())
    }

    #[inline(never)]
    fn does(&mut self, here: Stand<'_>, chore: Chore, with: Chores<'_>) -> Result<(), ProblemCode> {
        let memory = self.memory.as_mut().ok_or(ProblemCode::Failed)?;
        let (_, Brings::Chore(does), rest) = memory.has(here, &self.files, chore.module(), 0)? else {
            return Err(ProblemCode::Failed);
        };
        let stack = Stack::<CHORE>::place(rest).ok_or(ProblemCode::Full)?;
        // It hears by itself when it is time to stop, and has to come to its end then.
        here.end(stack.run(|inner| with(does, Stand::new(inner, here.stop())))).map_err(stopped)
    }

    fn bring(&mut self, here: Stand<'_>, extra: Extra, can_go: CanGo<'_>) -> Result<(), ProblemCode> {
        let Self { files, memory: Some(memory), kit, .. } = self else { return Err(ProblemCode::Failed) };
        let listed = files.find(extra.module())?;
        let size = listed.room().next_multiple_of(ALIGN);
        let held = held(memory.script());
        let noted = &mut memory.noted;
        let place = memory.room.find(size, held, can_go, &mut |gone| forgets(kit, noted, gone));
        memory.give(memory.room.script().min(place.unwrap_or(memory.place)));
        let at = place.filter(|at| memory.script <= *at).ok_or(ProblemCode::Full)?;
        let bytes = memory.block.bytes().get_mut(at..at + size).ok_or(ProblemCode::Full)?;
        let code = files.load(here, listed, bytes)?;
        // SAFETY: it was just put there.
        match (extra, unsafe { head(bytes) }.brings) {
            (Extra::Code(Code::Expressions), Brings::Natives(brought)) => kit.loaded.expressions = Some(brought),
            (Extra::Code(Code::Tables), Brings::Natives(brought)) => kit.loaded.tables = Some(brought),
            (Extra::Code(Code::Seldom), Brings::Natives(brought)) => kit.loaded.seldom = Some(brought),
            (Extra::Code(Code::Curves), Brings::Curves(brought)) => kit.loaded.curves = Some(brought),
            (Extra::Device(which), Brings::Device(brought)) => kit.put(which, brought),
            (Extra::Folders, Brings::Folders(brought)) => kit.folders = Some(brought),
            (Extra::Asks, Brings::Asks(brought)) => kit.asks = Some(brought),
            _ => return Err(ProblemCode::Failed),
        }
        memory.room.put(extra, at, size);
        if let Some(free) = memory.noted.iter_mut().find(|one| one.is_none()) {
            *free = Some((extra, code));
        }
        Ok(())
    }

    fn lets_go(&mut self, can_go: CanGo<'_>) -> bool {
        let Self { memory: Some(memory), kit, .. } = self else { return false };
        memory.room.lets_go(can_go).map(|gone| forgets(kit, &mut memory.noted, gone)).is_some()
    }

    fn kit(&self) -> &Modules {
        &self.kit
    }

    fn block(&mut self) -> &mut [u8] {
        self.memory.as_mut().map(Memory::script).unwrap_or_default()
    }

    fn free(&mut self) {
        (self.kit, self.memory) = (Modules::NONE, None);
    }
}
