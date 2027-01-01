// SPDX-License-Identifier: GPL-3.0-only

//! What is read of the card without running anything: the scripts of a folder, the text of one, and what it can do.

use core::cell::Cell;
use core::ops::{ControlFlow, Range};

use oxiflipper_app::Tell;
use oxiflipper_design::{Line, free_name};
use oxiflipper_ports::{Folder, Missed, Path, PlainFiles, Stand, Stopped};
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_storage::{Error, File, Place};
use oxiflipper_ui::Ending;

use super::host::plain;
use super::life::{Life, Source};
use super::texts::{BACK, Long, part, tell_part};
use crate::work::{Found, Listed, ROOM, Short, Sort, Use, Uses, Way};
use crate::{Of, PROGRAMS, TYPES, is};

pub const fn problem(error: Error) -> ProblemCode {
    match error {
        Error::Gone => ProblemCode::NoCard,
        Error::Damaged | Error::Unknown | Error::Corrupt => ProblemCode::CardUnreadable,
        Error::Full => ProblemCode::Full,
        Error::FolderFull => ProblemCode::FolderFull,
        Error::Protected | Error::Locked => ProblemCode::CardLocked,
        Error::NoLog => ProblemCode::InTheWay,
        Error::NotFound | Error::NotAFolder => ProblemCode::NotFound,
        Error::Exists => ProblemCode::Exists,
        Error::Changed => ProblemCode::Changed,
        Error::TooLarge => ProblemCode::TooLong,
        Error::InUse | Error::Unfinished => ProblemCode::Busy,
        Error::BadName | Error::IsAFolder | Error::NotEmpty | Error::Inside => ProblemCode::Invalid,
    }
}

/// Why a work comes to its end before it is done.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Halt {
    Stopped,
    Problem(ProblemCode),
}

impl From<Stopped> for Halt {
    fn from(Stopped: Stopped) -> Self {
        Self::Stopped
    }
}

impl From<ProblemCode> for Halt {
    fn from(code: ProblemCode) -> Self {
        Self::Problem(code)
    }
}

impl From<Error> for Halt {
    fn from(error: Error) -> Self {
        Self::Problem(problem(error))
    }
}

impl From<Missed> for Halt {
    fn from(missed: Missed) -> Self {
        match missed {
            Missed::Stopped => Self::Stopped,
            Missed::Card(error) => error.into(),
        }
    }
}

impl From<Halt> for Ending {
    fn from(halt: Halt) -> Self {
        match halt {
            Halt::Stopped => Self::Stopped,
            Halt::Problem(code) => Self::Failed(code),
        }
    }
}

/// Where a job tells what it finds out. It waits until there is room for that.
#[derive(Clone, Copy)]
pub struct Says<'s> {
    pub tell: &'s Tell<'s, Found>,
    pub here: Stand<'s>,
}

impl Says<'_> {
    #[inline(never)]
    pub fn fact(self, found: Found) -> Result<(), Stopped> {
        self.here.end(self.tell.fact(found))
    }

    // A fact is large, and these are told by functions that much else is done from: it is not on the stack of those then.

    /// This script is paused, so nothing else can be done.
    #[inline(never)]
    pub fn is_paused(self, life: &Life) -> Result<(), Stopped> {
        let hears_back = life.is_listening(Source::Before);
        self.fact(Found::Paused { path: life.path.clone(), hears_back })
    }

    #[inline(never)]
    pub fn ends(self, line: u32, has_printed: bool) -> Result<(), Stopped> {
        self.fact(Found::Ended { line, has_printed })
    }

    #[inline(never)]
    pub fn hears_back(self) -> Result<(), Stopped> {
        self.fact(Found::HearsBack)
    }

    #[inline(never)]
    pub fn text(self, text: &str) -> Result<(), Stopped> {
        self.fact(Found::Text(crate::work::Piece::of(text)))
    }

    #[inline(never)]
    pub fn text_ends(self, from: u32, whole: u32) -> Result<(), Stopped> {
        self.fact(Found::TextEnds { from, whole })
    }
}

/// A path as a script and a person write it.
pub fn on_card(path: &str) -> Result<Path<'_>, Error> {
    if path == "/ext" {
        return Ok(Folder::CARD.itself());
    }
    let rest = ["/ext/", "/any/"].into_iter().find_map(|root| path.strip_prefix(root));
    Folder::CARD.path(rest.ok_or(Error::NotFound)?)
}

/// The scripts of a folder, inside of the two that have scripts, but for the one that is over the others.
pub fn list(files: PlainFiles<'_>, folder: &Way, first: &str, says: Says<'_>) -> Result<(), Halt> {
    for (kind, sort) in [(TYPES, Sort::Types), (PROGRAMS, Sort::Program)] {
        let root = kind.0;
        let path = match folder.as_str() {
            "" => Line::of(root),
            folder => Line::from_format(format_args!("{root}/{folder}")),
        };
        let mut from = Some(Place::default());
        while let Some(place) = from {
            // The card is free again before anything is told.
            let mut one = None;
            let list = files.list(on_card(path.as_str())?, place, &mut |listed| {
                if one.is_some() {
                    return ControlFlow::Break(());
                }
                if is_shown(&listed, kind) {
                    one = Some((Line::of(listed.name), if listed.info.is_folder { Sort::Folder } else { sort }));
                }
                ControlFlow::Continue(())
            });
            from = match list {
                Ok(next) => next,
                Err(Missed::Card(Error::NotFound)) => None,
                Err(missed) => return Err(missed.into()),
            };
            let Some((name, sort)) = one else { continue };
            let is_first = first.strip_prefix(path.as_str()).and_then(|rest| rest.strip_prefix('/'));
            if is_first != Some(name.as_str()) {
                says.fact(Found::Entry { name, sort })?;
            }
        }
    }
    Ok(())
}

/// A part of a file, with the places that its bytes have there.
struct Piece {
    bytes: [u8; ROOM + BACK],
    count: usize,
    from: usize,
}

impl Long for Piece {
    fn range(&self) -> Range<usize> {
        self.from..self.from + self.count
    }

    fn byte(&self, at: usize) -> u8 {
        self.bytes[at - self.from]
    }
}

/// The text of a file around this place.
pub fn read(files: PlainFiles<'_>, file: &mut File, look: u32, says: Says<'_>) -> Result<(), Halt> {
    let whole = file.size() as usize;
    let look = (look as usize).min(whole.saturating_sub(ROOM / 2));
    let mut piece = Piece { bytes: [0; _], count: 0, from: look.saturating_sub(BACK) };
    piece.count = files.read(file, piece.from as u64, &mut piece.bytes)?;
    let mut range = part(&piece, look as u32);
    // The first line at hand began before that.
    if piece.from > 0 && range.start == piece.from {
        let end = look.clamp(range.start, range.end);
        let letter = || (range.start..end).find(|at| piece.is_between(*at)).unwrap_or(range.start);
        range.start = piece.line(range.start..end).unwrap_or_else(letter);
    }
    Ok(tell_part(says, &piece, range, whole)?)
}

/// Where a line begins. The first one is number 1.
pub fn line_at(files: PlainFiles<'_>, file: &mut File, line: u32) -> Result<u32, Halt> {
    let (mut at, mut left) = (0, line.saturating_sub(1));
    let mut bytes = [0; 256];
    while left > 0 {
        let count = files.read(file, at, &mut bytes)?;
        if count == 0 {
            break;
        }
        for byte in &bytes[..count] {
            at += 1;
            left -= u32::from(*byte == b'\n');
            if left == 0 {
                break;
            }
        }
    }
    Ok(at as u32)
}

/// How much is looked at in one go, and how long what names a module can be after that.
const STEP: usize = 256;
const AHEAD: usize = 96;

/// What a script can do, by the modules that it names.
pub fn uses(files: PlainFiles<'_>, file: &mut File) -> Result<Uses, Halt> {
    let mut names = Names::default();
    let mut bytes = [0; STEP + AHEAD];
    let mut at = 0;
    loop {
        let count = files.read(file, at, &mut bytes)?;
        let is_last = count < bytes.len();
        names.look(&bytes[..count], if is_last { count } else { STEP });
        if is_last {
            return Ok(names.uses);
        }
        at += STEP as u64;
    }
}

/// The same for a line that was typed, after others that did this.
pub fn uses_of(line: &str, before: Uses) -> Uses {
    let mut names = Names { uses: before, ..Names::default() };
    names.look(line.as_bytes(), line.len());
    names.uses
}

const fn is_in_name(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'$')
}

/// What the names of a script say, one after the other.
#[derive(Default)]
struct Names {
    uses: Uses,
    /// The one before, and what the script calls the radio, if that is known.
    last: Short,
    radio: Short,
    /// The byte before.
    before: u8,
}

impl Names {
    /// Goes over so many of these bytes. The others are there for the name that begins last.
    fn look(&mut self, bytes: &[u8], count: usize) {
        for start in 0..count {
            let before = core::mem::replace(&mut self.before, bytes[start]);
            if !is_in_name(before) && is_in_name(bytes[start]) {
                self.name(&bytes[start..], before == b'.');
            }
        }
    }

    fn name(&mut self, bytes: &[u8], is_member: bool) {
        let length = bytes.iter().position(|byte| !is_in_name(*byte)).unwrap_or(bytes.len());
        let (name, rest) = bytes.split_at(length);
        let rest = rest.trim_ascii_start();
        let quoted = || rest.first().filter(|byte| matches!(byte, b'"' | b'\'')).map(|_| rest);
        let called = || rest.strip_prefix(b"(").map(<[u8]>::trim_ascii_start);
        match name {
            b"require" | b"import" if !is_member => {
                if let Some(module) = called() {
                    self.module(module, true);
                } else if let Some(module) = quoted() {
                    self.module(module, false);
                }
            }
            // Of an `import` or an `export`.
            b"from" if !is_member => quoted().into_iter().for_each(|module| self.module(module, false)),
            // Whatever is in the other file.
            b"load" if !is_member && called().is_some() => self.uses = self.uses.with(Use::Unsaid),
            // This is how the radio on the pins gets its power.
            b"setup" if self.uses.have(Use::Listening) => {
                if !is_member || self.radio.as_str().is_empty() || self.last == self.radio {
                    self.uses = self.uses.with(Use::Power);
                }
            }
            // Nothing else has a function with this name, and nothing else of the radio sends.
            b"transmitFile" => self.uses = self.uses.with(Use::Radio),
            _ => {}
        }
        self.last = super::texts::cut(name);
    }

    /// The module that is named here, or a file, or something that the script puts together.
    fn module(&mut self, bytes: &[u8], is_call: bool) {
        let name = bytes.split_first().and_then(|(quote, rest)| {
            let end = rest.iter().position(|byte| byte == quote).filter(|_| matches!(quote, b'"' | b'\''))?;
            let is_whole = !is_call || rest.get(end + 1..)?.trim_ascii_start().first() == Some(&b')');
            str::from_utf8(rest.get(..end)?).ok().filter(|name| is_whole && !name.starts_with(['.', '/']))
        });
        let one = name.map_or(Some(Use::Unsaid), |name| Use::of(plain(name)));
        self.uses = one.map_or(self.uses, |one| self.uses.with(one));
        if one == Some(Use::Listening) {
            self.radio = self.last.clone();
        }
    }
}

/// Makes another file beside a script, with the same in it and the next name that is free.
pub fn copy(files: PlainFiles<'_>, path: &str) -> Result<Line, Halt> {
    let (folder, name) = path.rsplit_once('/').ok_or(Error::BadName)?;
    for number in 1_u32..1000 {
        let left = Cell::new(number);
        // The ones that were looked at are there.
        let to = free_name(name, |_| left.replace(left.get().saturating_sub(1)) > 0).ok_or(Error::BadName)?;
        let to = Line::from_format(format_args!("{folder}/{}", to.as_str()));
        if files.find(on_card(to.as_str())?)?.is_some() {
            continue;
        }
        let mut file = files.open(on_card(path)?)?;
        let size = file.size();
        files.save(on_card(to.as_str())?, &mut |saving| saving.copy(&mut file, 0..size))?;
        return Ok(to);
    }
    Err(Error::Exists.into())
}

/// The scripts of a folder as a program gets them: their paths, one to a line, as many as there is room for. The folders
/// that are in it end with a slash. `from` is how many it had before.
pub fn paths(files: PlainFiles<'_>, folder: &str, from: u32) -> Result<Listed, Halt> {
    let mut listed = Listed::default();
    let mut seen = 0;
    for (kind, _) in [(TYPES, Sort::Types), (PROGRAMS, Sort::Program)] {
        let path = match folder {
            "" => Line::of(kind.0),
            folder => Line::from_format(format_args!("{}/{folder}", kind.0)),
        };
        let mut place = Some(Place::default());
        while let Some(from_here) = place {
            let list = files.list(on_card(path.as_str())?, from_here, &mut |one| {
                if listed.next > 0 {
                    return ControlFlow::Break(());
                }
                if is_shown(&one, kind) {
                    seen += 1;
                    if seen > from && !listed.push(path.as_str(), one.name, one.info.is_folder) {
                        listed.next = seen - 1;
                        return ControlFlow::Break(());
                    }
                }
                ControlFlow::Continue(())
            });
            place = match list {
                Ok(next) if listed.next == 0 => next,
                Ok(_) | Err(Missed::Card(Error::NotFound)) => None,
                Err(missed) => return Err(missed.into()),
            };
        }
    }
    Ok(listed)
}

/// Whether something in a folder is a script, or a folder that can have some.
fn is_shown(one: &oxiflipper_ports::Listed<'_>, kind: Of) -> bool {
    let is_ours = if one.info.is_folder { one.name != "assets" } else { is(one.name, kind) };
    is_ours && !one.info.is_hidden && !one.is_cut && !one.name.starts_with('.')
}
