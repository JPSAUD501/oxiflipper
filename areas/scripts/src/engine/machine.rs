// SPDX-License-Identifier: GPL-3.0-only

//! Where a script and the two halves of its engine are.
//!
//! The half that reads files and the half that runs them take turns in one place of the device, and each of them is loaded
//! when its turn comes. So whoever runs scripts here never has them: it says what it wants to do with one, and a
//! [`Machine`] sees to it that this half is there for as long as that takes.

use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_script::{
    Classes, File, FileDoor, JavaScript, Language, Object, Script, ScriptDoor, TypeScript, prepare,
};

/// The memory of one script, and the engine for it.
///
/// Between any two of these calls the script is [put down](Script::pause) in its block, and nothing else of it is
/// anywhere. A call that is dropped halfway puts it down too, so that it goes on from there.
#[allow(async_fn_in_trait, reason = "one task has it, and nothing here goes to another thread")]
pub trait Machine {
    /// Takes the memory for a new script, whose first file is in this language, and gives the block. It is
    /// [prepared](oxiflipper_script::prepare). What was there before is gone.
    async fn begin(&mut self, language: Language) -> Result<(), ProblemCode>;

    /// Takes the memory for a script that comes back from the card, of exactly this size. Its bytes go into the block.
    async fn take(&mut self, language: Language, size: usize) -> Result<&mut [u8], ProblemCode>;

    /// Has the half that reads files in this language, and opens a file with it: see [`File::open`].
    async fn read<T>(
        &mut self,
        name: &[u8],
        language: Language,
        names: Option<Object>,
        with: impl AsyncFnOnce(&mut dyn FileDoor) -> T,
    ) -> Result<T, ProblemCode>;

    /// Has the half that runs, and takes the script up: see [`Script::resume`].
    async fn run<T>(
        &mut self,
        classes: &Classes,
        with: impl AsyncFnOnce(&mut dyn ScriptDoor) -> T,
    ) -> Result<T, ProblemCode>;

    /// The script that was put down, as it goes to the card. Nothing when there is none.
    fn block(&mut self) -> &mut [u8];

    /// Lets go of the script and of its memory.
    fn free(&mut self);
}

/// A machine that has both halves at hand, for a computer. `BLOCK` and `SCRATCH` are what a script has on the device, and
/// what its reader works in.
pub struct AtHand<const BLOCK: usize, const SCRATCH: usize> {
    block: [u8; BLOCK],
    scratch: [u8; SCRATCH],
    /// How much of the block the script has.
    size: usize,
}

impl<const BLOCK: usize, const SCRATCH: usize> Default for AtHand<BLOCK, SCRATCH> {
    fn default() -> Self {
        Self::new()
    }
}

impl<const BLOCK: usize, const SCRATCH: usize> AtHand<BLOCK, SCRATCH> {
    pub const fn new() -> Self {
        Self { block: [0; BLOCK], scratch: [0; SCRATCH], size: 0 }
    }
}

/// Something that has to be put down, whenever this goes.
struct Open<T, F: FnMut(T)>(Option<T>, F);

impl<T, F: FnMut(T)> Drop for Open<T, F> {
    fn drop(&mut self) {
        if let Some(open) = self.0.take() {
            (self.1)(open);
        }
    }
}

impl<const BLOCK: usize, const SCRATCH: usize> Machine for AtHand<BLOCK, SCRATCH> {
    async fn begin(&mut self, _: Language) -> Result<(), ProblemCode> {
        self.size = BLOCK;
        prepare(&mut self.block).map_err(|_| ProblemCode::Failed)
    }

    async fn take(&mut self, _: Language, size: usize) -> Result<&mut [u8], ProblemCode> {
        let block = self.block.get_mut(..size).ok_or(ProblemCode::Failed)?;
        self.size = size;
        Ok(block)
    }

    async fn read<T>(
        &mut self,
        name: &[u8],
        language: Language,
        names: Option<Object>,
        with: impl AsyncFnOnce(&mut dyn FileDoor) -> T,
    ) -> Result<T, ProblemCode> {
        let (block, scratch) = (self.block.get_mut(..self.size).unwrap_or_default(), &mut self.scratch);
        match language {
            Language::JavaScript => {
                let file = File::<JavaScript>::open(block, name, scratch, names);
                let mut file = Open(file, |file| _ = File::close(file));
                Ok(with(file.0.as_mut().ok_or(ProblemCode::Failed)?).await)
            }
            Language::TypeScript => {
                let file = File::<TypeScript>::open(block, name, scratch, names);
                let mut file = Open(file, |file| _ = File::close(file));
                Ok(with(file.0.as_mut().ok_or(ProblemCode::Failed)?).await)
            }
        }
    }

    async fn run<T>(
        &mut self,
        classes: &Classes,
        with: impl AsyncFnOnce(&mut dyn ScriptDoor) -> T,
    ) -> Result<T, ProblemCode> {
        let script = Script::resume(self.block.get_mut(..self.size).unwrap_or_default(), classes);
        let mut script = Open(script, |script| _ = Script::pause(script));
        Ok(with(script.0.as_mut().ok_or(ProblemCode::Failed)?).await)
    }

    fn block(&mut self) -> &mut [u8] {
        self.block.get_mut(..self.size).unwrap_or_default()
    }

    fn free(&mut self) {
        self.size = 0;
    }
}
