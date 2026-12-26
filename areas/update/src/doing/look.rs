// SPDX-License-Identifier: GPL-3.0-only

//! What only looks at the card, and the copy of the settings. It goes without a [`Workspace`](oxiflipper_update::Workspace).

use core::ops::ControlFlow;

use oxiflipper_app::Tell;
use oxiflipper_design::Text;
use oxiflipper_files::Place as Start;
use oxiflipper_packs::{PictureReader, Size, Slides};
use oxiflipper_ports::Stop;
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_storage::{Error, Info, Place as InFolder};
use oxiflipper_ui::{Ending, Language, card_code};
use oxiflipper_update::{Files as _, LAST, Part, Problem, Reason, Step};
use oxiflipper_updating::ASKED;

use super::{Asker, OnCard, Ports, Walk, beside, described, fields, is_file, known_speed, news_of, save, until};
use crate::{
    packages::{Place, called, news_in},
    work::{Asked, Found, Last, Outcome, ROWS, Work},
};

pub async fn look(work: &Work, ports: Ports<'_>, asker: Asker<'_>, stop: &Stop, tell: &Tell<'_, Found>) -> Ending {
    until(work, asker, stop, || begin(work, ports, tell)).await.map_or_else(|ending| ending, |()| Ending::Done)
}

async fn begin(work: &Work, ports: Ports<'_>, tell: &Tell<'_, Found>) -> Result<(), ProblemCode> {
    let card = &mut OnCard::new(ports.card, Some(tell));
    match work {
        Work::Look => find(card, ports, tell).await?,
        Work::Describe { place } => {
            let (package, _) = described(card, place, ports).await.map_err(card_code)?;
            tell.fact(Found::Package(package)).await;
        }
        Work::News { place, language } => _ = news(card, place, *language, None, tell).await?,
        Work::Last => {
            if let Some(last) = last(card, ports).await? {
                tell.fact(Found::Last(last)).await;
            }
        }
        Work::Page { place, is_first, at, language } => {
            page(card, place, (*is_first, *at, *language), ports, tell).await?;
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

async fn find(card: &mut OnCard<'_, '_>, ports: Ports<'_>, tell: &Tell<'_, Found>) -> Result<(), ProblemCode> {
    if is_file(card, LAST).await.map_err(card_code)? {
        tell.fact(Found::HasLast).await;
    }
    if let Some(speed) = known_speed(card).await? {
        tell.fact(Found::Speed(speed)).await;
    }
    let mut walk = Walk::START;
    while let Some(place) = walk.next(card).await.map_err(card_code)? {
        let found = match place {
            Some(place) => Found::Package(described(card, &place, ports).await.map_err(card_code)?.0),
            None => Found::Unnamed,
        };
        tell.fact(found).await;
    }
    Ok(())
}

/// Tells all that is new, or only one thing of it, and gives how many there are. Each is a line of the text.
async fn news(
    card: &mut OnCard<'_, '_>,
    place: &Place,
    language: Language,
    only: Option<u8>,
    tell: &Tell<'_, Found>,
) -> Result<u8, ProblemCode> {
    let mut file = match card.open(beside(place, news_in(language)).as_str()).await {
        Err(Error::NotFound) => {
            let other = news_of(card, place).await.map_err(card_code)?.ok_or(ProblemCode::NotFound)?;
            card.open(beside(place, news_in(other)).as_str()).await.map_err(card_code)?
        }
        file => file.map_err(card_code)?,
    };
    let (mut from, mut count, mut is_inside) = (Start::START, 0_u8, false);
    loop {
        // One line at a time, because telling it can wait for whoever looks.
        let mut line = None;
        let flow = card.files.read_text(&mut file, from, |part| {
            let text = core::str::from_utf8(part.raw).unwrap_or_default();
            let next = Start { offset: part.end(), line: part.place.line + u32::from(part.is_last) };
            line = Some((Text::<256>::of(text), next, part.is_last));
            ControlFlow::Break(())
        });
        let _ = flow.await.map_err(card_code)?;
        let Some((text, next, is_last)) = line.filter(|(_, next, _)| next.offset > from.offset) else {
            return Ok(count);
        };
        from = next;
        // A line can come in more than one part, and one with nothing in it is no news.
        if text.as_str().trim().is_empty() {
            is_inside &= !is_last;
            continue;
        }
        count = count.saturating_add(u8::from(!is_inside));
        is_inside = !is_last;
        if only.is_none_or(|only| only + 1 == count) {
            tell.fact(Found::Text(text)).await;
        }
    }
}

/// How the last update ended, or nothing when there was none.
async fn last(card: &mut OnCard<'_, '_>, ports: Ports<'_>) -> Result<Option<Last>, ProblemCode> {
    let mut last = Last::default();
    let (mut step, mut reason, mut part, mut percent) = (None, None, None, 0);
    let is_there = fields(card, LAST, &mut |key, value| match key {
        "Package" => last.name = called(value),
        "Folder" => last.folder = Text::of(value.trim_end_matches('/')),
        "Result" => last.result = Outcome::named(value),
        "Step" => step = Step::named(value),
        "Reason" => reason = Reason::named(value),
        "File" => part = Part::named(value),
        "Percent" => percent = value.parse().unwrap_or(0),
        "In the trash" => last.thrown = value.parse().unwrap_or(0),
        _ => {}
    })
    .await?;
    if !is_there {
        return Ok(None);
    }
    last.problem = step.zip(reason).map(|(step, reason)| Problem { step, reason, part, percent });
    let (mut asked, mut folder) = (Asked::default(), Text::<64>::default());
    let is_there = fields(card, ASKED, &mut |key, value| match key {
        "Folder" => folder = Text::of(value),
        "From" => asked.from = Text::of(value),
        "Date" => asked.date = Text::of(value),
        "By" => asked.by_program = value == "program",
        _ => {}
    })
    .await?;
    // The recovery can have installed another one since.
    last.asked = (is_there && folder.as_str() == last.folder.as_str()).then_some(asked);
    if let Some(place) = last.package()
        && (news_of(card, &place).await.map_err(card_code)?.is_some()
            || pictures(card, &place, last.asked.is_none(), ports).await?.is_some())
    {
        last.story = Some(place);
    }
    Ok(Some(last))
}

/// The file with the pictures that a package brings, when it brings some. It can have others for whoever did not have
/// Oxiflipper before, and that is when nobody asked for the update here.
async fn pictures(
    card: &mut OnCard<'_, '_>,
    place: &Place,
    is_first: bool,
    ports: Ports<'_>,
) -> Result<Option<Text<200>>, ProblemCode> {
    let name = match described(card, place, ports).await {
        Ok((_, Some(description))) if !description.pictures.is_empty() => description.pictures,
        Ok(_) | Err(Error::NotFound) => return Ok(None),
        Err(error) => return Err(card_code(error)),
    };
    let first = is_first.then_some("firstboot.bin");
    for name in [first, Some(&*name)].into_iter().flatten() {
        let path = beside(place, name);
        if is_file(card, path.as_str()).await.map_err(card_code)? {
            return Ok(Some(path));
        }
    }
    Ok(None)
}

/// One thing that is new, with its picture.
async fn page(
    card: &mut OnCard<'_, '_>,
    place: &Place,
    (is_first, at, language): (bool, u8, Language),
    ports: Ports<'_>,
    tell: &Tell<'_, Found>,
) -> Result<(), ProblemCode> {
    let sentences = match news(card, place, language, Some(at), tell).await {
        Err(ProblemCode::NotFound) => 0,
        sentences => sentences?,
    };
    let slides = match pictures(card, place, is_first, ports).await? {
        Some(path) => picture(card, path.as_str(), at, tell).await?,
        None => 0,
    };
    if sentences.max(slides) == 0 {
        return Err(ProblemCode::NotFound);
    }
    tell.fact(Found::Pages(sentences.max(slides))).await;
    Ok(())
}

/// Gives how many pictures there are.
async fn picture(card: &mut OnCard<'_, '_>, path: &str, number: u8, tell: &Tell<'_, Found>) -> Result<u8, ProblemCode> {
    let mut file = card.open(path).await.map_err(card_code)?;
    let mut start = [0; Slides::BYTES];
    card.read(&mut file, 0, &mut start).await.map_err(card_code)?;
    let slides = Slides::read(&start).map_err(|_| ProblemCode::Invalid)?;
    if number >= slides.pictures {
        return Ok(slides.pictures);
    }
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
    tell.fact(Found::Picture { width, height }).await;
    for some in rows.chunks(ROWS) {
        let mut piece = [0; ROWS];
        piece.iter_mut().zip(some).for_each(|(to, dots)| *to = dots.reverse_bits());
        tell.fact(Found::Rows(piece)).await;
    }
    Ok(slides.pictures)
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
