// SPDX-License-Identifier: GPL-3.0-only

//! Where a script and the two halves of its engine are.
//!
//! The half that reads files and the half that runs them take turns in one place of the device, and each of them is loaded
//! when its turn comes. So whoever runs scripts here never has them: it says what it wants to do with one, and a
//! [`Machine`] sees to it that this half is there for as long as that takes.

use oxiflipper_ports::Stand;
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_script::{
    Classes, Code, File, FileDoor, JavaScript, Language, Loaded, Object, Part, Script, ScriptDoor, TypeScript, held,
    prepare, resize,
};

use super::asks::ASKS;
use super::chores::{Chore, Does};
use super::devices::{Kit, Module, Which};
use super::room::Room;
use super::storage::folders;

/// The methods of a script that are files of their own. They come as code, which has to be of the same version as the
/// engine, so it is the machine that has them.
pub trait Library {
    /// How many bytes a part is, if it is there.
    fn size(&self, part: Part) -> Option<usize>;

    /// Copies a part to the place that the script [made](ScriptDoor::room_for_part) for it.
    fn read(&mut self, here: Stand<'_>, part: Part, into: &mut [u8]) -> Result<(), ProblemCode>;
}

/// Code that is a file of its own, and stays for as long as its script.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Extra {
    /// The script [needs](oxiflipper_script::Event::NeedsCode) it.
    Code(Code),
    /// The script asked for it with `require`.
    Device(Which),
    /// What it does with `storage`, when that is more than to have files open.
    Folders,
    /// What every script asks for a few times: see [`Asks`](super::Asks).
    Asks,
    /// It only stays until it is done.
    Chore(Chore),
}

impl Extra {
    /// The name of its file.
    pub fn module(self) -> &'static str {
        match self {
            Self::Code(code) => code.module(),
            Self::Device(which) => which.module(),
            Self::Folders => "script_folders",
            Self::Asks => "script_asks",
            Self::Chore(chore) => chore.module(),
        }
    }
}

/// What is done with a file while the half that reads is there.
pub type Reads<'w> = &'w mut dyn FnMut(&mut dyn FileDoor);

/// What is done with a script while the half that runs is there.
pub type Runs<'w> = &'w mut dyn FnMut(&mut dyn ScriptDoor, &mut dyn Library, &Kit);

/// Whether a script can do without this until it asks for it again.
pub type CanGo<'w> = &'w dyn Fn(Extra) -> bool;

/// What is done with the code of a chore.
pub type Chores<'w> = &'w mut dyn FnMut(Does, Stand<'_>);

/// The memory of one script, and the engine for it.
///
/// Between any two of these calls the script is [put down](Script::pause) in its block, and nothing else of it is
/// anywhere.
pub trait Machine {
    /// Takes the memory for a new script, whose first file is in this language, and gives the block. It is
    /// [prepared](oxiflipper_script::prepare). What was there before is gone.
    fn begin(&mut self, here: Stand<'_>, language: Language) -> Result<(), ProblemCode>;

    /// Takes the memory for a script that comes back from the card, of exactly this size. Its bytes go into the block.
    fn take(&mut self, language: Language, size: usize) -> Result<&mut [u8], ProblemCode>;

    /// Has the half that reads files in this language, and opens a file with it: see [`File::open`].
    fn read(
        &mut self,
        here: Stand<'_>,
        name: &[u8],
        language: Language,
        names: Option<Object>,
        with: Reads<'_>,
    ) -> Result<(), ProblemCode>;

    /// Has the half that runs, and takes the script up: see [`Script::resume`].
    fn run(&mut self, here: Stand<'_>, classes: &Classes, with: Runs<'_>) -> Result<(), ProblemCode>;

    /// Loads this, and keeps it for as long as it has the script, or until another one needs its place. `can_go` says of
    /// what is there whether it can. [`ProblemCode::Full`] when there is no memory for it.
    fn bring(&mut self, here: Stand<'_>, extra: Extra, can_go: CanGo<'_>) -> Result<(), ProblemCode>;

    /// Lets go of one that it brought, for more room, and says whether one could go. The script has it with the next run.
    fn lets_go(&mut self, can_go: CanGo<'_>) -> bool;

    /// Has the code of a chore in the place of the halves for as long as `with` takes, and says where that stands.
    fn does(&mut self, here: Stand<'_>, chore: Chore, with: Chores<'_>) -> Result<(), ProblemCode>;

    /// What it brought.
    fn kit(&self) -> &Kit;

    /// The script that was put down, as it goes to the card. Nothing when there is none.
    fn block(&mut self) -> &mut [u8];

    /// Lets go of the script, of its memory and of what it brought.
    fn free(&mut self);
}

/// A machine that has both halves at hand, for a computer. `BLOCK` and `SCRATCH` are what a script has on the device, and
/// what its reader works in.
pub struct AtHand<const BLOCK: usize, const SCRATCH: usize> {
    block: [u8; BLOCK],
    scratch: [u8; SCRATCH],
    /// How much of the block the script has.
    size: usize,
    library: fn(Part) -> &'static [u8],
    kit: Kit,
    /// The code takes nothing of the block here, and the script has as much as if it did.
    room: Room,
    sizes: fn(Extra) -> usize,
}

/// The code of the parts at hand, which is nothing for one that is not there.
pub struct Shelf(fn(Part) -> &'static [u8]);

impl Library for Shelf {
    fn size(&self, part: Part) -> Option<usize> {
        Some((self.0)(part).len()).filter(|size| *size > 0)
    }

    fn read(&mut self, _: Stand<'_>, part: Part, into: &mut [u8]) -> Result<(), ProblemCode> {
        into.iter_mut().zip((self.0)(part)).for_each(|(place, byte)| *place = *byte);
        Ok(())
    }
}

impl<const BLOCK: usize, const SCRATCH: usize> AtHand<BLOCK, SCRATCH> {
    /// `sizes` says how many bytes each piece of code has on the device.
    pub const fn new(library: fn(Part) -> &'static [u8], sizes: fn(Extra) -> usize) -> Self {
        let room = Room::new(BLOCK);
        Self { block: [0; BLOCK], scratch: [0; SCRATCH], size: 0, library, kit: Kit::NONE, room, sizes }
    }

    /// The script has all that is before this from now on.
    fn give(&mut self, end: usize) {
        if end != self.size && resize(&mut self.block, self.size, end) {
            self.size = end;
        }
    }
}

impl<const BLOCK: usize, const SCRATCH: usize> Machine for AtHand<BLOCK, SCRATCH> {
    fn begin(&mut self, _: Stand<'_>, _: Language) -> Result<(), ProblemCode> {
        self.size = BLOCK;
        prepare(&mut self.block).map_err(|_| ProblemCode::Failed)
    }

    fn take(&mut self, _: Language, size: usize) -> Result<&mut [u8], ProblemCode> {
        let block = self.block.get_mut(..size).ok_or(ProblemCode::Failed)?;
        self.size = size;
        Ok(block)
    }

    fn read(
        &mut self,
        _: Stand<'_>,
        name: &[u8],
        language: Language,
        names: Option<Object>,
        with: Reads<'_>,
    ) -> Result<(), ProblemCode> {
        let (block, scratch) = (self.block.get_mut(..self.size).unwrap_or_default(), &mut self.scratch);
        match language {
            Language::JavaScript => {
                let mut file = File::<JavaScript>::open(block, name, scratch, names).ok_or(ProblemCode::Failed)?;
                with(&mut file);
                _ = File::close(file);
            }
            Language::TypeScript => {
                let mut file = File::<TypeScript>::open(block, name, scratch, names).ok_or(ProblemCode::Failed)?;
                with(&mut file);
                _ = File::close(file);
            }
        }
        Ok(())
    }

    fn run(&mut self, _: Stand<'_>, classes: &Classes, with: Runs<'_>) -> Result<(), ProblemCode> {
        self.give(self.room.script());
        classes.bring(self.kit.loaded);
        let block = self.block.get_mut(..self.size).unwrap_or_default();
        let mut script = Script::resume(block, classes).ok_or(ProblemCode::Failed)?;
        with(&mut script, &mut Shelf(self.library), &self.kit);
        _ = Script::pause(script);
        Ok(())
    }

    fn bring(&mut self, _: Stand<'_>, extra: Extra, can_go: CanGo<'_>) -> Result<(), ProblemCode> {
        let (held, bytes) = (held(self.block()), (self.sizes)(extra));
        let place = self.room.find(bytes, held, can_go, &mut |gone| self.kit.drop(gone));
        self.give(self.room.script().min(place.unwrap_or(BLOCK)));
        let at = place.filter(|at| self.size <= *at).ok_or(ProblemCode::Full)?;
        self.room.put(extra, at, bytes);
        let loaded = &mut self.kit.loaded;
        match extra {
            Extra::Code(Code::Expressions) => loaded.expressions = Loaded::ALL.expressions,
            Extra::Code(Code::Curves) => loaded.curves = Loaded::ALL.curves,
            Extra::Code(Code::Tables) => loaded.tables = Loaded::ALL.tables,
            Extra::Code(Code::Seldom) => loaded.seldom = Loaded::ALL.seldom,
            Extra::Device(which) => self.kit.put(which, Module::of(which).ok_or(ProblemCode::NotFound)?),
            Extra::Folders => self.kit.folders = Some(folders),
            Extra::Asks => self.kit.asks = Some(ASKS),
            Extra::Chore(_) => return Err(ProblemCode::Failed),
        }
        Ok(())
    }

    fn lets_go(&mut self, can_go: CanGo<'_>) -> bool {
        self.room.lets_go(can_go).map(|gone| self.kit.drop(gone)).is_some()
    }

    fn does(&mut self, here: Stand<'_>, chore: Chore, with: Chores<'_>) -> Result<(), ProblemCode> {
        with(chore.code(), here);
        Ok(())
    }

    fn kit(&self) -> &Kit {
        &self.kit
    }

    fn block(&mut self) -> &mut [u8] {
        self.block.get_mut(..self.size).unwrap_or_default()
    }

    fn free(&mut self) {
        (self.size, self.kit, self.room) = (0, Kit::NONE, Room::new(BLOCK));
    }
}
