// SPDX-License-Identifier: GPL-3.0-only

use core::ops::ControlFlow;

use oxiflipper_design::Text;
use oxiflipper_files::Place as Start;
use oxiflipper_rescue::DESCRIPTION;
use oxiflipper_storage::Error;
use oxiflipper_update::{Files as _, LAST, Part, Problem, Reason, Step};

use crate::{ASKED, OnCard, Place, beside, called, look::has_news};

/// How the last update ended.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Last {
    /// None for a word that this version does not know.
    pub result: Option<Outcome>,
    pub problem: Option<Problem>,
    pub name: Text<40>,
    pub folder: Text<64>,
    /// So many files that the person had changed are in the trash.
    pub thrown: u32,
    /// The package, when it is still there and says what is new.
    pub news: Option<Place>,
    /// Only when it was asked for here.
    pub asked: Option<Asked>,
}

/// What is written down as an update is asked for, because nobody knows it after the restart.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Asked {
    pub from: Text<16>,
    /// "2026-12-25 14:30".
    pub date: Text<16>,
    pub by_program: bool,
    /// What the parts were put back for: see [`Word`](crate::Word). It is nothing for an update.
    pub wants: Option<Text<32>>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Outcome {
    Done,
    /// The firmware is there, and its files for the card are not.
    WithoutFiles,
    /// Another firmware is there, or was until now.
    AnotherFirmware,
    Failed,
}

impl Outcome {
    const ALL: [Self; 4] = [Self::Done, Self::WithoutFiles, Self::AnotherFirmware, Self::Failed];

    /// As the updater writes it.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Done => "done",
            Self::WithoutFiles => "without files",
            Self::AnotherFirmware => "another firmware",
            Self::Failed => "failed",
        }
    }

    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|outcome| outcome.name() == name)
    }
}

/// How the last update ended, or nothing when there was none.
pub async fn last(card: &mut OnCard<'_, '_>) -> Result<Option<Last>, Error> {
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
        "For" => asked.wants = Some(Text::of(value)),
        _ => {}
    })
    .await?;
    let place =
        Place::whole(beside(&Text::from_format(format_args!("{}/", last.folder.as_str())), DESCRIPTION).as_str());
    if let Some(place) = place
        && has_news(card, &place).await?
    {
        last.news = Some(place);
    }
    // The recovery can have installed another one since.
    last.asked = (is_there && folder.as_str() == last.folder.as_str()).then_some(asked);
    Ok(Some(last))
}

/// Gives each field of a small text, and says whether there is such a file.
async fn fields(card: &mut OnCard<'_, '_>, name: &str, each: &mut dyn FnMut(&str, &str)) -> Result<bool, Error> {
    let mut file = match card.open(name).await {
        Err(Error::NotFound) => return Ok(false),
        file => file?,
    };
    let flow = card.files.read_text(&mut file, Start::START, |part| {
        if let Some(field) = part.field.filter(|_| part.is_first) {
            each(field.key, field.value.beginning().trim());
        }
        ControlFlow::<()>::Continue(())
    });
    let _ = flow.await?;
    Ok(true)
}

/// The screen that says how the update went, for the first start after one.
pub async fn screen_after(card: &mut OnCard<'_, '_>) -> Result<&'static str, Error> {
    let is_for_parts = last(card).await?.and_then(|last| last.asked).is_some_and(|asked| asked.wants.is_some());
    Ok(if is_for_parts { "parts.done" } else { "update.done" })
}
