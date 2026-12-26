// SPDX-License-Identifier: GPL-3.0-only

//! What only looks at the card, and the copy of the settings. It goes without a [`Workspace`](oxiflipper_update::Workspace).

use core::ops::ControlFlow;

use oxiflipper_app::Tell;
use oxiflipper_design::Text;
use oxiflipper_files::Place as Start;
use oxiflipper_ports::Stop;
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_rescue::DESCRIPTION;
use oxiflipper_storage::{Error, Info, Place as InFolder};
use oxiflipper_ui::{Ending, Language, card_code};
use oxiflipper_update::{Files as _, LAST, Part, Problem, Reason, Step};

use super::{ASKED, Asker, NEWS, OnCard, Ports, Walk, beside, described, has_news, is_file, save, until};
use crate::{
    packages::{Place, called},
    work::{Asked, Found, Last, Outcome, Work},
};

pub async fn look(work: &Work, ports: Ports<'_>, asker: Asker<'_>, stop: &Stop, tell: &Tell<'_, Found>) -> Ending {
    until(work, asker, stop, || begin(work, ports, tell)).await.map_or_else(|ending| ending, |()| Ending::Done)
}

async fn begin(work: &Work, ports: Ports<'_>, tell: &Tell<'_, Found>) -> Result<(), ProblemCode> {
    let card = &mut OnCard::new(ports.card, Some(tell));
    match work {
        Work::Look => find(card, ports, tell).await?,
        Work::WaitForCable => {
            while !ports.battery.charge().is_charging {
                ports.clock.sleep(500).await;
            }
        }
        Work::Describe { place } => {
            let package = described(card, place, ports).await.map_err(card_code)?;
            tell.fact(Found::Package(package)).await;
        }
        Work::News { place, language } => news(card, place, *language, tell).await?,
        Work::Last => {
            if let Some(last) = last(card).await? {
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

async fn find(card: &mut OnCard<'_, '_>, ports: Ports<'_>, tell: &Tell<'_, Found>) -> Result<(), ProblemCode> {
    if is_file(card, LAST).await.map_err(card_code)? {
        tell.fact(Found::HasLast).await;
    }
    let mut walk = Walk::START;
    while let Some(place) = walk.next(card).await.map_err(card_code)? {
        let found = match place {
            Some(place) => Found::Package(described(card, &place, ports).await.map_err(card_code)?),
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
    let [english, portuguese] = NEWS;
    let first = if language == Language::Portuguese { portuguese } else { english };
    let mut file = match card.open(beside(place, first).as_str()).await {
        Err(Error::NotFound) => card.open(beside(place, english).as_str()).await.map_err(card_code)?,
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

/// How the last update ended, or nothing when there was none.
async fn last(card: &mut OnCard<'_, '_>) -> Result<Option<Last>, ProblemCode> {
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
    let place =
        Place::whole(beside(&Text::from_format(format_args!("{}/", last.folder.as_str())), DESCRIPTION).as_str());
    if let Some(place) = place
        && has_news(card, &place).await.map_err(card_code)?
    {
        last.news = Some(place);
    }
    // The recovery can have installed another one since.
    last.asked = (is_there && folder.as_str() == last.folder.as_str()).then_some(asked);
    Ok(Some(last))
}

/// Gives each field of a small text, and says whether there is such a file.
async fn fields(card: &mut OnCard<'_, '_>, name: &str, each: &mut dyn FnMut(&str, &str)) -> Result<bool, ProblemCode> {
    let mut file = match card.open(name).await {
        Err(Error::NotFound) => return Ok(false),
        file => file.map_err(card_code)?,
    };
    let flow = card.files.read_text(&mut file, Start::START, |part| {
        if let Some(field) = part.field.filter(|_| part.is_first) {
            each(field.key, field.value.beginning().trim());
        }
        ControlFlow::<()>::Continue(())
    });
    let _ = flow.await.map_err(card_code)?;
    Ok(true)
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
