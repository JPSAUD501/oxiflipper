// SPDX-License-Identifier: GPL-3.0-only

//! What a program wants done with a card that no person has in hand.

use oxiflipper_design::Line;
use oxiflipper_ports::Files;
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_storage::Error;

use super::{Trouble, file, make, renumber, take_any};
use crate::{
    card::{InHand, New, Numbers, Uid},
    held::{Dump, Held},
    said,
    work::{Edit, Source},
};

fn made(new: New, uid: Uid, held: &mut Held) {
    make(new, [0; 6], held);
    renumber(&Numbers { uid, answers: None }, &mut held.dump);
}

/// Brings the card that a work is about into the memory, and says what it is. None when it is there already.
pub(super) async fn bring(files: &mut Files<'_>, of: &Source, held: &mut Held) -> Result<Option<InHand>, Trouble> {
    if !matches!(held.dump, Dump::Nothing) {
        return Ok(None);
    }
    match of {
        Source::Hand => Err(Error::NotFound.into()),
        Source::File(path) => file::open(files, path, held).await.map(Some),
        Source::New(new, uid) => {
            made(*new, *uid, held);
            Ok(said::sum(&mut held.dump))
        }
    }
}

/// Makes a card and says where its file goes, which is there for nobody else.
pub(super) async fn plan(files: &mut Files<'_>, path: &Line, is_numbered: bool) -> Result<Line, Trouble> {
    if !file::is_there(files, path.as_str()).await? {
        return Ok(path.clone());
    }
    if !is_numbered {
        return Err(Error::Exists.into());
    }
    let stem = path.as_str().strip_suffix(file::ENDING).ok_or(Error::BadName)?;
    for number in 2..100 {
        let path = Line::from_format(format_args!("{stem} {number}{}", file::ENDING));
        if !file::is_there(files, path.as_str()).await? {
            return Ok(path);
        }
    }
    Err(Error::Exists.into())
}

pub(super) fn store(new: New, uid: Uid, held: &mut Held) -> Option<InHand> {
    made(new, uid, held);
    said::sum(&mut held.dump)
}

/// Opens the card of a file, when it is still the one that the program read. With 0 it can be any.
pub(super) async fn open(
    files: &mut Files<'_>,
    path: &Line,
    revision: u32,
    held: &mut Held,
) -> Result<InHand, Trouble> {
    let card = file::open(files, path, held).await?;
    if revision != 0 && revision != card.revision {
        return Err(Trouble::Code(ProblemCode::Changed));
    }
    Ok(card)
}

pub(super) fn edit(edit: &Edit, card: &InHand, dump: &mut Dump) -> Result<(), ProblemCode> {
    match edit {
        Edit::Number(uid) => {
            if !card.kind.has_numbers() {
                return Err(ProblemCode::Unsupported);
            }
            if uid.bytes().len() != card.uid.bytes().len() || !card.kind.takes(uid) {
                return Err(ProblemCode::Invalid);
            }
            renumber(&Numbers { uid: *uid, answers: card.answers }, dump);
            Ok(())
        }
        Edit::Own { answers, takes_any } => {
            if answers.is_some() && card.answers.is_none() || takes_any.is_some() && card.has.takes_any.is_none() {
                return Err(ProblemCode::Unsupported);
            }
            if answers.is_some() {
                renumber(&Numbers { uid: card.uid, answers: *answers }, dump);
            }
            if let Some(takes) = takes_any {
                take_any(*takes, dump);
            }
            Ok(())
        }
        Edit::Memory { from, bytes, count } => {
            let (from, bytes) = (*from as usize, &bytes[..usize::from(*count)]);
            let end = from + bytes.len();
            match dump {
                Dump::Ultralight(card) => {
                    /// What comes before is the number of the tag, which has seven bytes and two checks.
                    const FIRST: usize = 9;
                    if from < FIRST || end > usize::from(card.total()) * 4 {
                        return Err(ProblemCode::Invalid);
                    }
                    for at in from / 4..end.div_ceil(4) {
                        let mut page = card.page(at as u16);
                        // Of one that nobody read, the rest is not known.
                        if page.is_none() && from <= at * 4 && end >= at * 4 + 4 {
                            page = Some([0; 4]);
                        }
                        let mut page = page.ok_or(ProblemCode::Invalid)?;
                        put(&mut page, at * 4, from, bytes);
                        card.set(at as u16, page);
                    }
                    Ok(())
                }
                Dump::V { card, .. } => {
                    let size = usize::from(card.size()).max(1);
                    if end > usize::from(card.blocks()) * size {
                        return Err(ProblemCode::Invalid);
                    }
                    for at in from / size..end.div_ceil(size) {
                        let mut block = [0; 32];
                        let block = block.get_mut(..size).ok_or(ProblemCode::Unsupported)?;
                        let is_all = from <= at * size && end >= (at + 1) * size;
                        match card.block(at as u16) {
                            Some(old) if old.is_read && old.data.len() == size => block.copy_from_slice(old.data),
                            Some(_) if is_all => {}
                            _ => return Err(ProblemCode::Invalid),
                        }
                        put(block, at * size, from, bytes);
                        card.write(at as u16, block);
                    }
                    Ok(())
                }
                _ => Err(ProblemCode::Unsupported),
            }
        }
    }
}

/// Puts what of these bytes belongs into a part of the memory that begins here.
fn put(part: &mut [u8], start: usize, from: usize, bytes: &[u8]) {
    for (at, place) in (start..).zip(part) {
        if let Some(byte) = at.checked_sub(from).and_then(|at| bytes.get(at)) {
            *place = *byte;
        }
    }
}
