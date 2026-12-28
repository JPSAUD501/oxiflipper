// SPDX-License-Identifier: GPL-3.0-only

//! What the person marked to have it at hand. Any area can mark its things, and none has to know where that is kept.
//!
//! Two hundred paths would be 51 KB, so they stay in their file. Here is only a number for each, in the order of the file:
//! enough to say at once whether something is a favorite and on which row, without the card. Each change is made here at
//! once, and waits as an [`Edit`] for whoever has the file.

use oxiflipper_design::{Line, Text};
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_stays::Stays;

use crate::look::Digest;

/// What a favorite, a row of the menu or an arrow can lead to.
#[derive(Clone, PartialEq, Eq, Debug, Stays)]
pub enum Target {
    /// What an area opens: a card, a remote, a signal.
    Thing(Line),
    /// A mod, by its name in the list of mods.
    Mod(Text<32>),
    /// Any other file.
    File(Line),
    Folder(Line),
    /// A screen of the device: "infrared.learn".
    Place(Text<32>),
    /// Something that the device does at once: "lock".
    Action(Text<32>),
}

impl Target {
    /// How its kind is called in a file, and what it leads to.
    pub fn parts(&self) -> (&'static str, &str) {
        match self {
            Self::Thing(path) => ("thing", path.as_str()),
            Self::File(path) => ("file", path.as_str()),
            Self::Folder(path) => ("folder", path.as_str()),
            Self::Mod(name) => ("mod", name.as_str()),
            Self::Place(name) => ("place", name.as_str()),
            Self::Action(name) => ("action", name.as_str()),
        }
    }

    /// What [`Target::parts`] gave. There is none for what does not fit, because half of a path is another one.
    pub fn read(kind: &str, to: &str) -> Option<Self> {
        if to.is_empty() {
            return None;
        }
        Some(match kind {
            "thing" => Self::Thing(Line::whole(to)?),
            "file" => Self::File(Line::whole(to)?),
            "folder" => Self::Folder(Line::whole(to)?),
            "mod" => Self::Mod(Text::whole(to)?),
            "place" => Self::Place(Text::whole(to)?),
            "action" => Self::Action(Text::whole(to)?),
            _ => return None,
        })
    }

    /// The number by which it is known here and to a program. The area of a thing and the list of files mean the same by a
    /// path, whatever they call it.
    pub fn id(&self) -> u32 {
        let (kind, to) = self.parts();
        let mut digest = Digest::new();
        digest.add(if matches!(self, Self::Thing(_) | Self::File(_) | Self::Folder(_)) {
            &[]
        } else {
            kind.as_bytes()
        });
        digest.add(to.as_bytes());
        digest.sum()
    }

    /// The same after what was at `from` went to `to`: it, or something in it.
    pub fn moved(&self, from: &str, to: &str) -> Option<Self> {
        let (kind, path) = self.parts();
        let rest = path.strip_prefix(from).filter(|rest| rest.is_empty() || rest.starts_with('/'))?;
        let path = Line::from_format(format_args!("{to}{rest}"));
        (path.as_str().len() == to.len() + rest.len()).then(|| Self::read(kind, path.as_str())).flatten()
    }
}

/// What is to be done to the file of the favorites. Rows are those of the file as the edits before left it.
#[derive(Clone, PartialEq, Eq, Debug, Stays)]
#[allow(clippy::large_enum_variant, reason = "there is no heap to put the paths in")]
pub enum Edit {
    /// A new row before this one, or at the end.
    Add {
        at: usize,
        target: Target,
    },
    Remove {
        at: usize,
    },
    /// This row goes to that place.
    Shift {
        from: usize,
        to: usize,
    },
    /// Each row for `from`, or for something in it, is for `to` now. It is over when all are given again with
    /// [`Favorites::fill`], because only the file knows what was in a folder. Nothing else changes until then.
    Moved {
        from: Line,
        to: Line,
    },
    /// The rows are those that the list came with, and nothing else.
    Reset,
}

/// So many edits can wait. Writing one takes less time than the person needs for the next key.
const WAITING: usize = 2;

#[derive(Stays)]
pub struct Favorites {
    ids: [u32; Self::MOST],
    count: usize,
    /// The first one is the next to be done.
    edits: [Option<Edit>; WAITING],
    /// The file was read.
    is_there: bool,
    /// The file has more rows than there is room for here.
    is_cut: bool,
}

impl Default for Favorites {
    /// In its place at once: the shell is made where the stack is at its deepest, and this would be there a second time.
    #[inline(always)]
    fn default() -> Self {
        Self { ids: [0; Self::MOST], count: 0, edits: [const { None }; WAITING], is_there: false, is_cut: false }
    }
}

impl Favorites {
    pub const MOST: usize = 200;

    fn ids(&self) -> &[u32] {
        &self.ids[..self.count]
    }

    pub const fn count(&self) -> usize {
        self.count
    }

    /// The row of this one, if it is a favorite.
    pub fn row(&self, target: &Target) -> Option<usize> {
        let id = target.id();
        self.ids().iter().position(|other| *other == id)
    }

    /// Another number whenever the list is another one, for whoever read it.
    pub fn revision(&self) -> u32 {
        let mut digest = Digest::new();
        self.ids().iter().for_each(|id| digest.add(&id.to_le_bytes()));
        digest.sum()
    }

    /// Marks it, at the end or on this row, and gives the row. One that is there stays where it is.
    pub fn add(&mut self, target: Target, at: Option<usize>) -> Result<usize, ProblemCode> {
        if let Some(row) = self.row(&target) {
            return Ok(row);
        }
        self.can_change()?;
        if self.count == Self::MOST {
            return Err(ProblemCode::Full);
        }
        let at = at.unwrap_or(self.count).min(self.count);
        self.ids[at..=self.count].rotate_right(1);
        self.ids[at] = target.id();
        self.count += 1;
        self.wait_for(Edit::Add { at, target });
        Ok(at)
    }

    /// Takes the mark away, and gives the row that it had. What goes to the trash keeps that row with it, and
    /// [`Favorites::add`] puts it back there.
    pub fn remove(&mut self, target: &Target) -> Result<Option<usize>, ProblemCode> {
        let Some(at) = self.row(target) else { return Ok(None) };
        self.remove_row(at)?;
        Ok(Some(at))
    }

    /// The same for whoever only knows the row.
    pub fn remove_row(&mut self, at: usize) -> Result<(), ProblemCode> {
        if at >= self.count {
            return Err(ProblemCode::NotFound);
        }
        self.can_change()?;
        self.ids[at..self.count].rotate_left(1);
        self.count -= 1;
        self.wait_for(Edit::Remove { at });
        Ok(())
    }

    /// Carries a row to another place.
    pub fn shift(&mut self, from: usize, to: usize) -> Result<(), ProblemCode> {
        if from.max(to) >= self.count {
            return Err(ProblemCode::NotFound);
        }
        if from == to {
            return Ok(());
        }
        self.can_change()?;
        match from < to {
            true => self.ids[from..=to].rotate_left(1),
            false => self.ids[to..=from].rotate_right(1),
        }
        self.wait_for(Edit::Shift { from, to });
        Ok(())
    }

    /// What was at `from` is at `to` now, with all that is in it, and its mark goes with it. An area says it with
    /// [`Around::has_moved`](crate::Around::has_moved).
    pub fn moved(&mut self, from: &Line, to: &Line, is_folder: bool) -> Result<(), ProblemCode> {
        let row = self.row(&Target::File(from.clone()));
        if row.is_none() && (!is_folder || self.count == 0) {
            return Ok(());
        }
        self.can_change()?;
        if let Some(row) = row {
            self.ids[row] = Target::File(to.clone()).id();
        }
        self.wait_for(Edit::Moved { from: from.clone(), to: to.clone() });
        Ok(())
    }

    /// Gives the list the rows that it came with, which are these.
    pub fn reset(&mut self, first: impl Iterator<Item = Target>) -> Result<(), ProblemCode> {
        self.can_change()?;
        self.count = 0;
        first.for_each(|target| self.bring(&target));
        self.wait_for(Edit::Reset);
        Ok(())
    }

    fn can_change(&self) -> Result<(), ProblemCode> {
        match self.edits.last() {
            _ if !self.is_there => Err(ProblemCode::NoCard),
            _ if self.is_cut => Err(ProblemCode::TooLong),
            Some(None) if !matches!(self.next(), Some(Edit::Moved { .. })) => Ok(()),
            _ => Err(ProblemCode::Busy),
        }
    }

    fn wait_for(&mut self, edit: Edit) {
        if let Some(place) = self.edits.iter_mut().find(|place| place.is_none()) {
            *place = Some(edit);
        }
    }

    /// What to do to the file next. It stays until [`Favorites::is_done`] says that the file has it.
    pub const fn next(&self) -> Option<&Edit> {
        self.edits[0].as_ref()
    }

    pub fn is_done(&mut self) {
        self.edits[0] = None;
        self.edits.rotate_left(1);
    }

    /// All that is in the file, in its order, as it is read or read again. More than there is room for stays in the file and
    /// has no row. Nothing can be changed in such a list, because whoever writes it anew would lose the rest:
    /// [`ProblemCode::TooLong`].
    pub fn fill(&mut self, all: impl Iterator<Item = Target>) {
        self.read_again();
        all.for_each(|target| self.bring(&target));
        self.is_read();
    }

    /// The same for whoever reads the file piece by piece: it is read again from its start. Nothing can be changed until
    /// it is all there.
    pub fn read_again(&mut self) {
        *self = Self::default();
    }

    /// The next row of the file.
    pub fn bring(&mut self, target: &Target) {
        if let Some(place) = self.ids.get_mut(self.count) {
            *place = target.id();
            self.count += 1;
        } else {
            self.is_cut = true;
        }
    }

    /// It has more rows than the ones that came.
    pub fn is_longer(&mut self) {
        self.is_cut = true;
    }

    /// That was all.
    pub fn is_read(&mut self) {
        self.is_there = true;
    }

    /// Whether the file was read, so that there is something to change.
    pub const fn is_there(&self) -> bool {
        self.is_there
    }

    /// The card is out, or another one is in. What waited is lost, and nothing can be changed. The rows are still known,
    /// because some of them lead to what is on the device.
    pub fn forget(&mut self) {
        (self.is_there, self.edits) = (false, [const { None }; WAITING]);
    }
}
