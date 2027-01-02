// SPDX-License-Identifier: GPL-3.0-only

//! What only looks at the card. It goes without a [`Workspace`](oxiflipper_update::Workspace).

use oxiflipper_design::Text;
use oxiflipper_packages::{Place, Walk, beside, is_file, known_speed, last, look_at, news_in, news_of, path, pictures};
use oxiflipper_packs::{PictureReader, Size, Slides};
use oxiflipper_ports::{Missed, PlainFiles};
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_storage::{Error, File};
use oxiflipper_ui::{Ending, Language};
use oxiflipper_update::LAST;

use super::{Doing, Until, missed};
use crate::work::{Found, ROWS, Work};

pub fn look(work: &Work, doing: Doing<'_>) -> Ending {
    let doing = &doing;
    doing.ended(match work {
        Work::Look => find(doing),
        Work::Describe { place } => describe(place, doing),
        Work::News { place, language } => news(place, *language, None, doing).map(drop),
        Work::Last => tell_last(doing),
        Work::Page { place, is_first, at, language } => page(place, *is_first, *at, *language, doing),
        _ => Err(Ending::Failed(ProblemCode::Unsupported)),
    })
}

#[inline(never)]
fn tell_last(doing: &Doing<'_>) -> Until<()> {
    match last(doing.files()).map_err(missed)? {
        Some(last) => doing.says(Found::Last(last)),
        None => Ok(()),
    }
}

#[inline(never)]
fn find(doing: &Doing<'_>) -> Until<()> {
    let (files, mut walk) = (doing.files(), Walk::START);
    if is_file(files, LAST).map_err(missed)? {
        doing.says(Found::HasLast)?;
    }
    if let Some(speed) = known_speed(files).map_err(missed)? {
        doing.says(Found::Speed(speed))?;
    }
    while let Some(place) = walk.next(files).map_err(missed)? {
        if !is_file(files, place.as_str()).map_err(missed)? {
            continue;
        }
        match Place::whole(place.as_str()) {
            Some(place) => describe(&place, doing)?,
            None => doing.says(Found::Unnamed)?,
        }
    }
    Ok(())
}

/// Tells what a package says about itself.
#[inline(never)]
pub(super) fn describe(place: &Place, doing: &Doing<'_>) -> Until<()> {
    doing.says(Found::Package(look_at(doing.files(), place, &doing.ports.machine.chip()).map_err(missed)?))
}

fn open(files: PlainFiles<'_>, name: &str) -> Result<File, Missed> {
    files.open(path(name)?)
}

/// Tells all that is new, or only one thing of it, and gives how many there are. Each is a line of the text.
#[inline(never)]
fn news(place: &Place, language: Language, only: Option<u8>, doing: &Doing<'_>) -> Until<u8> {
    let files = doing.files();
    let mut file = match open(files, beside(place, news_in(language)).as_str()) {
        Err(Missed::Card(Error::NotFound)) => {
            let other = news_of(files, place).map_err(missed)?.ok_or(Ending::Failed(ProblemCode::NotFound))?;
            open(files, beside(place, news_in(other)).as_str()).map_err(missed)?
        }
        file => file.map_err(missed)?,
    };
    let (mut from, mut count, mut is_inside) = (0, 0_u8, false);
    loop {
        // As much of a line as comes at once, and a long one comes in more than one part.
        let mut bytes = [0; 256];
        let length = files.read(&mut file, from, &mut bytes).map_err(missed)?;
        let end = bytes[..length].iter().position(|byte| *byte == b'\n');
        let (text, mut taken) = whole_letters(&bytes[..end.unwrap_or(length)]);
        if taken == 0 && end.is_none() {
            return Ok(count);
        }
        let is_last = end == Some(taken) || (taken == length && length < bytes.len());
        taken += usize::from(end == Some(taken));
        from += taken as u64;
        // One with nothing in it is no news.
        let text = text.trim_end_matches('\r');
        if text.trim().is_empty() {
            is_inside &= !is_last;
            continue;
        }
        count = count.saturating_add(u8::from(!is_inside));
        is_inside = !is_last;
        if only.is_none_or(|only| only + 1 == count) {
            doing.says(Found::Text(Text::of(text)))?;
        }
    }
}

/// One thing that is new, with its picture.
#[inline(never)]
fn page(place: &Place, is_first: bool, at: u8, language: Language, doing: &Doing<'_>) -> Until<()> {
    let sentences = match news(place, language, Some(at), doing) {
        Err(Ending::Failed(ProblemCode::NotFound)) => 0,
        sentences => sentences?,
    };
    let path = pictures(doing.files(), place, is_first).map_err(missed)?;
    let slides = match path {
        Some(path) => picture(path.as_str(), at, doing)?,
        None => 0,
    };
    if sentences.max(slides) == 0 {
        return Err(Ending::Failed(ProblemCode::NotFound));
    }
    doing.says(Found::Pages(sentences.max(slides)))
}

/// Gives how many pictures there are.
#[inline(never)]
fn picture(path: &str, number: u8, doing: &Doing<'_>) -> Until<u8> {
    let files = doing.files();
    let mut file = open(files, path).map_err(missed)?;
    let mut read = |from: u64, into: &mut [u8]| files.read(&mut file, from, into).map_err(missed);
    let invalid = Ending::Failed(ProblemCode::Invalid);
    let mut start = [0; Slides::BYTES];
    read(0, &mut start)?;
    let slides = Slides::read(&start).map_err(|_| invalid)?;
    if number >= slides.pictures {
        return Ok(slides.pictures);
    }
    let mut from = Slides::BYTES as u64;
    let mut length = [0; Slides::LENGTH];
    for each in 0..=number {
        read(from, &mut length)?;
        from += Slides::LENGTH as u64;
        if each < number {
            from += u64::from(u16::from_le_bytes(length));
        }
    }
    let mut room = [0; Size::MOST_BYTES];
    let mut reader = PictureReader::new(slides.size, &mut room).map_err(|_| invalid)?;
    let (mut left, mut piece) = (usize::from(u16::from_le_bytes(length)), [0; 128]);
    while left > 0 {
        let most = left.min(piece.len());
        let count = read(from, &mut piece[..most])?;
        if count == 0 || !reader.read(&piece[..count]) {
            break;
        }
        from += count as u64;
        left -= count;
    }
    let rows = reader.finish().map_err(|_| invalid)?.rows;
    doing.says(Found::Picture { width: slides.size.width(), height: slides.size.height() })?;
    for some in rows.chunks(ROWS) {
        let mut piece = [0; ROWS];
        piece.iter_mut().zip(some).for_each(|(to, dots)| *to = dots.reverse_bits());
        doing.says(Found::Rows(piece))?;
    }
    Ok(slides.pictures)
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
