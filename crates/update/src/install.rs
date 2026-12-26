// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_rescue::{Flash, Journal, NotWritten, PAGE, Page, Path, Piece, State, finish};

use crate::{Checked, Files, Part, Problem, Reason, Step};

/// From which firmware to which, as far as the part that always stays is concerned.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Way {
    /// It is there and stays there. A loss of power never leaves the device without a way on.
    Stay,
    /// Another firmware goes, and our part comes first.
    Arrive,
    /// Ours goes, and our part goes last.
    Leave,
    /// Neither is there anymore, because the chip did not take a page while the first ones changed. The updater is
    /// still in RAM, and tries again.
    Finish,
}

/// The next thing to do to the flash.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Act {
    /// Write down that the firmware is not whole from here on.
    NoteWriting,
    /// Write down that it is whole again, and that its files come next.
    NoteFiles,
    /// Leave the page erased. Without its first page the chip starts the bootloader in its ROM by itself, and does not
    /// run into the rest.
    Clear(Page),
    /// Make the page as it is in the package, when it is not so already.
    Put(Page),
    /// Read it back.
    Compare(Page),
}

/// The order in which a firmware takes the place of another one. It has no memory of its own to lose: when it was cut,
/// it is made again from what is there, and what is done already takes no time.
#[derive(Clone, Copy, Debug)]
pub struct Install {
    way: Way,
    path: Path,
    end: u8,
    /// The turn of the order, and how far it is in that.
    turn: usize,
    at: u8,
}

#[derive(Clone, Copy)]
enum Turn {
    NoteWriting,
    NoteFiles,
    ClearFirst,
    /// From this page to before that one.
    Put(u8, u8),
    Compare(u8, u8),
}

impl Install {
    pub const fn new(way: Way, path: Path, end: u8) -> Self {
        Self { way, path, end, turn: 0, at: 0 }
    }

    fn turns(&self) -> &'static [Turn] {
        use Turn::{ClearFirst, Compare, NoteFiles, NoteWriting, Put};
        const LAST: u8 = Page::COUNT;
        const RESIDENT: u8 = Page::RESIDENT;
        const FIRMWARE: u8 = Page::FIRMWARE;
        match self.way {
            Way::Stay => &[NoteWriting, Put(FIRMWARE, LAST), Compare(FIRMWARE, LAST), NoteFiles],
            // The other firmware does not work without its first page, so that one goes first. Ours works from the
            // moment when its first page is whole, and then goes on by itself.
            Way::Arrive => &[
                ClearFirst,
                Put(1, RESIDENT),
                NoteWriting,
                Put(0, 1),
                Put(FIRMWARE, LAST),
                Compare(0, RESIDENT),
                Compare(FIRMWARE, LAST),
                NoteFiles,
            ],
            // Our part goes on by itself for as long as it is there. The journal goes with it.
            Way::Leave => &[
                NoteWriting,
                Put(FIRMWARE, LAST),
                Compare(FIRMWARE, LAST),
                ClearFirst,
                Put(1, FIRMWARE),
                Put(0, 1),
                Compare(0, FIRMWARE),
            ],
            Way::Finish => &[ClearFirst, Put(1, LAST), Put(0, 1), Compare(0, LAST)],
        }
    }

    /// The step that this is in, and how much of it is done.
    pub fn progress(&self) -> (Step, u8) {
        let step = if let Some(Turn::Compare(..)) = self.turns().get(self.turn) { Step::Compare } else { Step::Write };
        // A step can have several turns.
        let pages = |turns: &[Turn]| -> u32 {
            let count = |turn: &Turn| match (step, turn) {
                (Step::Write, Turn::Put(from, to)) | (Step::Compare, Turn::Compare(from, to)) => {
                    u32::from((*to).min(self.end).saturating_sub(*from))
                }
                _ => 0,
            };
            turns.iter().map(count).sum()
        };
        let done = pages(self.turns().get(..self.turn).unwrap_or_default()) + u32::from(self.at);
        (step, (done * 100 / pages(self.turns()).max(1)) as u8)
    }
}

impl Iterator for Install {
    type Item = Act;

    fn next(&mut self) -> Option<Act> {
        loop {
            let turn = *self.turns().get(self.turn)?;
            let act = match turn {
                Turn::Put(from, to) | Turn::Compare(from, to) => {
                    let page = Page::new(from + self.at).filter(|page| page.number() < to.min(self.end));
                    let Some(page) = page else {
                        (self.turn, self.at) = (self.turn + 1, 0);
                        continue;
                    };
                    self.at += 1;
                    return Some(if matches!(turn, Turn::Put(..)) { Act::Put(page) } else { Act::Compare(page) });
                }
                Turn::NoteWriting => Act::NoteWriting,
                Turn::NoteFiles => Act::NoteFiles,
                Turn::ClearFirst => Act::Clear(Page::FIRST),
            };
            self.turn += 1;
            return Some(act);
        }
    }
}

/// Does all that an [`Install`] says.
pub fn write<C: Files, F: Flash>(
    files: &mut C,
    package: &Checked,
    flash: &mut F,
    journal: &mut Journal,
    mut install: Install,
    bytes: &mut [u8; PAGE],
    tell: &mut dyn FnMut(Step, u8),
) -> Result<(), Problem> {
    // The page that the power cut last time can read as if it was right, and lose that later. It is the one before the
    // first that is not right.
    let mut is_suspect = matches!(journal.state(), State::Writing(_));
    let mut before = None;
    let no_firmware = |reason| Step::Write.problem(reason).with(Part::Firmware);
    let Some(image) = &package.image else { return Ok(()) };
    let name = package.path(&package.package.firmware).map_err(no_firmware)?;
    let file = &mut finish(files.open(&name)).map_err(|error| no_firmware(Reason::reading(error)))?;
    let mut note = |flash: &mut F, state| journal.note(flash, state).map_err(|NotWritten| Reason::NotWritten);
    loop {
        let (step, percent) = install.progress();
        let Some(act) = install.next() else { return Ok(()) };
        tell(step, percent);
        let failed = |reason| step.problem(reason).at(percent);
        match act {
            Act::NoteWriting => note(flash, State::Writing(install.path)).map_err(failed)?,
            Act::NoteFiles => note(flash, State::Files(install.path)).map_err(failed)?,
            Act::Clear(page) => flash.erase(page).map_err(|NotWritten| failed(Reason::NotWritten))?,
            Act::Put(page) => {
                if !finish(image.page(files, file, page, bytes)).map_err(no_firmware)? {
                    continue;
                }
                if is(flash, page, bytes) {
                    before = Some(page);
                    continue;
                }
                if is_suspect && let Some(before) = before.take().filter(|before| before.number() >= Page::FIRMWARE) {
                    finish(image.page(files, file, before, bytes)).map_err(no_firmware)?;
                    put(flash, before, bytes).map_err(failed)?;
                    finish(image.page(files, file, page, bytes)).map_err(no_firmware)?;
                }
                is_suspect = false;
                put(flash, page, bytes).map_err(failed)?;
            }
            Act::Compare(page) => {
                // Nothing was wrong, so it was the last one.
                if let Some(before) = before.take().filter(|before| is_suspect && before.number() >= Page::FIRMWARE) {
                    finish(image.page(files, file, before, bytes)).map_err(no_firmware)?;
                    put(flash, before, bytes).map_err(failed)?;
                }
                is_suspect = false;
                let has_page = finish(image.page(files, file, page, bytes)).map_err(no_firmware)?;
                if has_page && !is(flash, page, bytes) {
                    return Err(failed(Reason::NotEqual));
                }
            }
        }
    }
}

fn is(flash: &mut impl Flash, page: Page, bytes: &[u8; PAGE]) -> bool {
    let mut there = [0; 256];
    bytes
        .chunks_exact(there.len())
        .enumerate()
        .all(|(at, bytes)| flash.read(page, at * bytes.len(), &mut there).is_ok() && there == bytes)
}

/// The first piece comes last, so a page that was cut never begins as one that is whole.
fn put(flash: &mut impl Flash, page: Page, bytes: &[u8; PAGE]) -> Result<(), Reason> {
    /// A page that did not take it can take it the next time.
    const TRIES: usize = 3;
    let pieces: &[Piece] = bytes.as_chunks().0;
    let mut result = Err(Reason::NotWritten);
    for _ in 0..TRIES {
        let mut write = || {
            flash.erase(page)?;
            for (at, piece) in pieces.iter().enumerate().skip(1).chain(pieces.iter().enumerate().take(1)) {
                if *piece != [0xff; 8] {
                    flash.write(page, at, piece)?;
                }
            }
            Ok(())
        };
        result = match write() {
            Err(NotWritten) => Err(Reason::NotWritten),
            Ok(()) if is(flash, page, bytes) => return Ok(()),
            Ok(()) => Err(Reason::NotEqual),
        };
    }
    result
}
