// SPDX-License-Identifier: GPL-3.0-only

//! What a program wants done with a card that no person has in hand.

use oxiflipper_design::Line;
use oxiflipper_ports::Files;
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_storage::Error;

use super::{Trouble, file, make, renumber, take_any};
use crate::{
    card::{New, Numbers, Uid, Unnamed},
    held::{Dump, Held},
    part::Cards,
    said,
    work::{Edit, Source},
};

fn made(new: New, uid: Uid, held: &mut Held) {
    make(new, [0; 6], held);
    renumber(&Numbers { uid, answers: None }, &mut held.dump);
}

/// Makes the card that a program said, when that is what a work is about. One that is in a file is in hand by now.
pub(super) fn bring<C: Cards>(of: &Source, held: &mut Held) -> Result<Option<Unnamed>, Trouble> {
    match of {
        _ if !held.is_empty() => Ok(None),
        Source::Hand | Source::File(_) => Err(Error::NotFound.into()),
        Source::New(new, uid) => {
            made(*new, *uid, held);
            Ok(said::sum::<C>(&mut held.dump))
        }
    }
}

/// Makes a card and says where its file goes, which is there for nobody else.
pub(super) async fn plan(files: &mut Files<'_>, path: &Line, is_numbered: bool) -> Result<Line, Trouble> {
    if !file::is_taken(files, path.as_str()).await? {
        return Ok(path.clone());
    }
    if !is_numbered {
        return Err(Error::Exists.into());
    }
    file::free_path(files, path.as_str()).await
}

pub(super) fn store<C: Cards>(new: New, uid: Uid, held: &mut Held) -> Option<Unnamed> {
    made(new, uid, held);
    said::sum::<C>(&mut held.dump)
}

pub(super) fn edit(edit: &Edit, card: &Unnamed, dump: &mut Dump) -> Result<(), ProblemCode> {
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
            let end = from.checked_add(bytes.len()).ok_or(ProblemCode::Invalid)?;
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
