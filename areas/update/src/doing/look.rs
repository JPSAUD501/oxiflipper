// SPDX-License-Identifier: GPL-3.0-only

//! What only looks at the card, and the copy of the settings. It goes without a [`Workspace`](oxiflipper_update::Workspace).

use core::ops::ControlFlow;

use oxiflipper_app::Tell;
use oxiflipper_design::Text;
use oxiflipper_files::Place as Start;
use oxiflipper_packages::{Asker, OnCard, Place, Ports, Walk, beside, described, is_file, last, news_in, news_of};
use oxiflipper_ports::{Stop, machine::Chip};
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_storage::{Error, Info, Place as InFolder};
use oxiflipper_ui::{Ending, Language, card_code};
use oxiflipper_update::{Files as _, LAST};

use super::{save, until};
use crate::work::{Found, Work};

pub async fn look(work: &Work, ports: Ports<'_>, asker: Asker<'_>, stop: &Stop, tell: &Tell<'_, Found>) -> Ending {
    until(work, asker, stop, || begin(work, ports, tell)).await.map_or_else(|ending| ending, |()| Ending::Done)
}

async fn begin(work: &Work, ports: Ports<'_>, tell: &Tell<'_, Found>) -> Result<(), ProblemCode> {
    let card = &mut OnCard::new(ports.card, None);
    match work {
        Work::Look => find(card, ports.machine.chip(), tell).await?,
        Work::Describe { place } => {
            let (package, _) = described(card, place, ports.machine.chip()).await.map_err(card_code)?;
            tell.fact(Found::Package(package)).await;
        }
        Work::News { place, language } => news(card, place, *language, tell).await?,
        Work::Last => {
            if let Some(last) = last(card).await.map_err(card_code)? {
                tell.fact(Found::Last(last)).await;
            }
        }
        Work::Backups => backups(card, tell).await?,
        Work::Save { to } => {
            let (place, bytes) = save(card, to.as_ref(), ports).await?;
            tell.fact(Found::Saved { place, bytes }).await;
        }
        _ => return Err(ProblemCode::Unsupported),
    }
    Ok(())
}

async fn find(card: &mut OnCard<'_, '_>, chip: Chip, tell: &Tell<'_, Found>) -> Result<(), ProblemCode> {
    if is_file(card, LAST).await.map_err(card_code)? {
        tell.fact(Found::HasLast).await;
    }
    let mut walk = Walk::START;
    while let Some(place) = walk.next(card).await.map_err(card_code)? {
        let found = match place {
            Some(place) => Found::Package(described(card, &place, chip).await.map_err(card_code)?.0),
            None => Found::Unnamed,
        };
        tell.fact(found).await;
    }
    Ok(())
}

async fn news(
    card: &mut OnCard<'_, '_>,
    place: &Place,
    language: Language,
    tell: &Tell<'_, Found>,
) -> Result<(), ProblemCode> {
    let mut file = match card.open(beside(place, news_in(language)).as_str()).await {
        Err(Error::NotFound) => {
            let other = news_of(card, place).await.map_err(card_code)?.ok_or(ProblemCode::NotFound)?;
            card.open(beside(place, news_in(other)).as_str()).await.map_err(card_code)?
        }
        file => file.map_err(card_code)?,
    };
    let mut from = Start::START;
    loop {
        // One line at a time, because telling it can wait for whoever looks.
        let mut line = None;
        let flow = card.files.read_text(&mut file, from, |part| {
            let (text, taken) = whole_letters(part.raw);
            let is_last = part.is_last && taken == part.raw.len();
            let offset = part.place.offset + taken as u32;
            line = Some((Text::of(text), Start { offset, line: part.place.line + u32::from(is_last) }));
            ControlFlow::Break(())
        });
        let _ = flow.await.map_err(card_code)?;
        let Some((text, next)) = line.filter(|(_, next)| next.offset > from.offset) else { return Ok(()) };
        tell.fact(Found::Text(text)).await;
        from = next;
    }
}

/// The text up to where a letter is cut or damaged, and how many bytes that takes. A cut letter is left for the next time,
/// and a damaged one is passed over.
fn whole_letters(bytes: &[u8]) -> (&str, usize) {
    let error = match core::str::from_utf8(bytes) {
        Ok(text) => return (text, bytes.len()),
        Err(error) => error,
    };
    let end = error.valid_up_to();
    let taken = match error.error_len() {
        Some(length) => end + length,
        // Nothing comes after it.
        None if end == 0 => bytes.len(),
        None => end,
    };
    (core::str::from_utf8(&bytes[..end]).unwrap_or_default(), taken)
}

async fn backups(card: &mut OnCard<'_, '_>, tell: &Tell<'_, Found>) -> Result<(), ProblemCode> {
    let mut next = Some(InFolder::START);
    while let Some(place) = next {
        let mut found = None;
        let mut each = |name: &str, info: Info| {
            if found.is_some() {
                return ControlFlow::Break(());
            }
            found = name.strip_suffix(".tar").filter(|_| !info.is_folder).and_then(Text::whole);
            ControlFlow::Continue(())
        };
        next = match card.list("backup", place, &mut each).await {
            Err(Error::NotFound) => None,
            next => next.map_err(card_code)?,
        };
        if let Some(name) = found {
            tell.fact(Found::Backup(name)).await;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    extern crate std;

    use std::{borrow::ToOwned as _, string::String};

    use super::*;

    #[test]
    fn a_long_line_loses_no_letter_where_it_is_cut() {
        let line = "a".to_owned() + &"é".repeat(300);
        let (mut text, mut rest) = (String::new(), line.as_bytes());
        while !rest.is_empty() {
            let (piece, taken) = whole_letters(&rest[..rest.len().min(256)]);
            text.push_str(piece);
            rest = &rest[taken..];
        }
        assert_eq!(text, line);
        assert_eq!(whole_letters(b"ol\xe1!"), ("ol", 3));
        assert_eq!(whole_letters(b"\xc3"), ("", 1));
    }
}
