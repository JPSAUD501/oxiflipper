// SPDX-License-Identifier: GPL-3.0-only

//! What is read of the card without running anything: the scripts of a folder, the text of one, and what it can do.

use core::ops::{ControlFlow, Range};

use oxiflipper_app::Tell;
use oxiflipper_design::Line;
use oxiflipper_ports::{Files, Folder, Path};
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_storage::{Error, File, Place};

use super::host::plain;
use super::texts::{BACK, Long, part, tell_part};
use crate::work::{Found, ROOM, Sort, Use, Uses, Way};
use crate::{PROGRAMS, TYPES, is};

pub const fn problem(error: Error) -> ProblemCode {
    match error {
        Error::Gone => ProblemCode::NoCard,
        Error::Damaged | Error::Unknown | Error::Corrupt => ProblemCode::CardUnreadable,
        Error::Full => ProblemCode::Full,
        Error::FolderFull => ProblemCode::FolderFull,
        Error::Protected => ProblemCode::CardLocked,
        Error::NoLog => ProblemCode::InTheWay,
        Error::NotFound | Error::NotAFolder => ProblemCode::NotFound,
        Error::Exists => ProblemCode::Exists,
        Error::Changed => ProblemCode::Changed,
        Error::TooLarge => ProblemCode::TooLong,
        Error::BadName | Error::IsAFolder | Error::NotEmpty | Error::Inside => ProblemCode::Invalid,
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
pub async fn list(files: &mut Files<'_>, folder: &Way, first: &str, tell: &Tell<'_, Found>) -> Result<(), Error> {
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
            let list = files.list(on_card(path.as_str())?, place, |listed| {
                if one.is_some() {
                    return ControlFlow::Break(());
                }
                let (name, info) = (listed.name, listed.info);
                let is_ours = if info.is_folder { name != "assets" } else { is(name, kind) };
                if is_ours && !info.is_hidden && !listed.is_cut && !name.starts_with('.') {
                    one = Some((Line::of(name), if info.is_folder { Sort::Folder } else { sort }));
                }
                ControlFlow::Continue(())
            });
            from = match list.await {
                Ok(next) => next,
                Err(Error::NotFound) => None,
                Err(error) => return Err(error),
            };
            let Some((name, sort)) = one else { continue };
            let is_first = first.strip_prefix(path.as_str()).and_then(|rest| rest.strip_prefix('/'));
            if is_first != Some(name.as_str()) {
                tell.fact(Found::Entry { name, sort }).await;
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
pub async fn read(files: &mut Files<'_>, file: &mut File, look: u32, tell: &Tell<'_, Found>) -> Result<(), Error> {
    let whole = file.size() as usize;
    let look = (look as usize).min(whole.saturating_sub(ROOM / 2));
    let mut piece = Piece { bytes: [0; _], count: 0, from: look.saturating_sub(BACK) };
    piece.count = files.read(file, piece.from as u64, &mut piece.bytes).await?;
    let mut range = part(&piece, look as u32);
    // The first line at hand began before that.
    if piece.from > 0 && range.start == piece.from {
        let end = look.clamp(range.start, range.end);
        let letter = || (range.start..end).find(|at| piece.is_between(*at)).unwrap_or(range.start);
        range.start = piece.line(range.start..end).unwrap_or_else(letter);
    }
    tell_part(tell, &piece, range, whole).await;
    Ok(())
}

/// Where a line begins. The first one is number 1.
pub async fn line_at(files: &mut Files<'_>, file: &mut File, line: u32) -> Result<u32, Error> {
    let (mut at, mut left) = (0, line.saturating_sub(1));
    let mut bytes = [0; 256];
    while left > 0 {
        let count = files.read(file, at, &mut bytes).await?;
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

/// How much is looked at in one go, and how long the call that gets a module can be after that.
const STEP: usize = 256;
const AHEAD: usize = 64;

/// What a script can do, by the modules that it names.
pub async fn uses(files: &mut Files<'_>, file: &mut File) -> Result<Uses, Error> {
    let mut uses = Uses::default();
    let mut bytes = [0; STEP + AHEAD];
    let (mut at, mut before) = (0, b' ');
    loop {
        let count = files.read(file, at, &mut bytes).await?;
        let new = if count < bytes.len() { count } else { STEP };
        for start in 0..new {
            let is_name = before.is_ascii_alphanumeric() || matches!(before, b'_' | b'$' | b'.');
            before = bytes[start];
            if !is_name && let Some(one) = use_at(&bytes[start..count]) {
                uses = uses.with(one);
            }
        }
        if count < bytes.len() {
            return Ok(uses);
        }
        at += new as u64;
    }
}

/// What begins here, if it is the call that gets a module, or the one that runs another file.
fn use_at(bytes: &[u8]) -> Option<Use> {
    let (rest, is_file) = match bytes.strip_prefix(b"require") {
        Some(rest) => (rest, false),
        None => (bytes.strip_prefix(b"load")?, true),
    };
    let rest = rest.trim_ascii_start().strip_prefix(b"(")?.trim_ascii_start();
    let quote = *rest.first()?;
    // Whatever is in the other file, or whatever the script puts together.
    if is_file || !matches!(quote, b'"' | b'\'') {
        return Some(Use::Unsaid);
    }
    let end = rest[1..].iter().position(|byte| *byte == quote)?;
    let (name, after) = (&rest[1..=end], &rest[end + 2..]);
    if after.trim_ascii_start().first() != Some(&b')') {
        return Some(Use::Unsaid);
    }
    Use::of(plain(str::from_utf8(name).ok()?))
}
