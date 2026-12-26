// SPDX-License-Identifier: GPL-3.0-only

//! What only looks at the card, and the copy of the settings. It goes without a [`Workspace`](oxiflipper_update::Workspace).

use core::ops::ControlFlow;

use oxiflipper_app::Tell;
use oxiflipper_design::Text;
use oxiflipper_files::Place as Start;
use oxiflipper_packages::{
    self as packages, OnCard, Place, Settings, Walk, beside, described, is_file, news_in, news_of, pictures, told,
    untold,
};
use oxiflipper_packs::{PictureReader, Size, Slides};
use oxiflipper_ports::Stop;
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_storage::{Error, Info, Place as InFolder};
use oxiflipper_ui::{Ending, Language, card_code};
use oxiflipper_update::{Files as _, LAST};

use super::{Asker, Ports, save, until};
use crate::work::{Found, ROWS, Work};

pub async fn look(work: &Work, ports: Ports<'_>, asker: Asker<'_>, stop: &Stop, tell: &Tell<'_, Found>) -> Ending {
    until(work, asker, stop, || begin(work, ports, tell)).await.map_or_else(|ending| ending, |()| Ending::Done)
}

async fn begin(work: &Work, ports: Ports<'_>, tell: &Tell<'_, Found>) -> Result<(), ProblemCode> {
    let card = &mut OnCard::new(ports.card, None);
    match work {
        Work::WaitForCable => {
            while !ports.battery.charge().is_charging {
                ports.clock.sleep(500).await;
            }
        }
        Work::Look => find(card, ports, tell).await?,
        Work::Describe { place } => {
            let (package, _) = described(card, place, ports.machine.chip()).await.map_err(card_code)?;
            tell.fact(Found::Package(package)).await;
        }
        Work::News { place, language } => news(card, place, *language, tell).await?,
        Work::Last { is_new } => last(card, *is_new, tell).await.map_err(card_code)?,
        Work::Picture { at } => picture(card, *at, tell).await?,
        Work::Backups => backups(card, tell).await?,
        Work::Save { to } => {
            let (place, bytes) = save(card, to.as_ref(), ports).await?;
            tell.fact(Found::Saved { place, bytes }).await;
        }
        _ => return Err(ProblemCode::Unsupported),
    }
    Ok(())
}

async fn find(card: &mut OnCard<'_, '_>, ports: Ports<'_>, tell: &Tell<'_, Found>) -> Result<(), ProblemCode> {
    if is_file(card, LAST).await.map_err(card_code)? {
        tell.fact(Found::HasLast).await;
    }
    let mut walk = Walk::START;
    while let Some(place) = walk.next(card).await.map_err(card_code)? {
        let found = match place {
            Some(place) => Found::Package(described(card, &place, ports.machine.chip()).await.map_err(card_code)?.0),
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
            let text = core::str::from_utf8(part.raw).unwrap_or_default();
            line =
                Some((Text::of(text), Start { offset: part.end(), line: part.place.line + u32::from(part.is_last) }));
            ControlFlow::Break(())
        });
        let _ = flow.await.map_err(card_code)?;
        let Some((text, next)) = line.filter(|(_, next)| next.offset > from.offset) else { return Ok(()) };
        tell.fact(Found::Text(text)).await;
        from = next;
    }
}

/// How the last update ended. With `is_new` the person sees it now for the first time, and then no start brings it again.
async fn last(card: &mut OnCard<'_, '_>, is_new: bool, tell: &Tell<'_, Found>) -> Result<(), Error> {
    if is_new {
        // An update that never began leaves nothing else that says so. What went wrong with the settings is there by now.
        untold(card, Settings::Kept).await?;
    }
    if let Some(last) = packages::last(card).await? {
        tell.fact(Found::Last(last)).await;
    }
    if is_new { told(card).await } else { Ok(()) }
}

async fn picture(card: &mut OnCard<'_, '_>, number: u8, tell: &Tell<'_, Found>) -> Result<(), ProblemCode> {
    let last = packages::last(card).await.map_err(card_code)?.ok_or(ProblemCode::NotFound)?;
    let path = pictures(card, &last).await.map_err(card_code)?.ok_or(ProblemCode::NotFound)?;
    let mut file = card.open(path.as_str()).await.map_err(card_code)?;
    let mut start = [0; Slides::BYTES];
    card.read(&mut file, 0, &mut start).await.map_err(card_code)?;
    let slides = Slides::read(&start).map_err(|_| ProblemCode::Invalid)?;
    let mut from = Slides::BYTES as u64;
    let mut length = [0; Slides::LENGTH];
    for each in 0..=number {
        card.read(&mut file, from, &mut length).await.map_err(card_code)?;
        from += Slides::LENGTH as u64;
        if each < number {
            from += u64::from(u16::from_le_bytes(length));
        }
    }
    let mut room = [0; Size::MOST_BYTES];
    let mut reader = PictureReader::new(slides.size, &mut room).map_err(|_| ProblemCode::Invalid)?;
    let (mut left, mut piece) = (usize::from(u16::from_le_bytes(length)), [0; 128]);
    while left > 0 {
        let most = left.min(piece.len());
        let count = card.read(&mut file, from, &mut piece[..most]).await.map_err(card_code)?;
        if count == 0 || !reader.read(&piece[..count]) {
            break;
        }
        from += count as u64;
        left -= count;
    }
    let rows = reader.finish().map_err(|_| ProblemCode::Invalid)?.rows;
    let (width, height) = (slides.size.width(), slides.size.height());
    tell.fact(Found::Picture { width, height, count: slides.pictures }).await;
    for some in rows.chunks(ROWS) {
        let mut piece = [0; ROWS];
        piece.iter_mut().zip(some).for_each(|(to, dots)| *to = dots.reverse_bits());
        tell.fact(Found::Rows(piece)).await;
    }
    Ok(())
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
