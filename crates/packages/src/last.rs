// SPDX-License-Identifier: GPL-3.0-only

use core::pin::pin;

use oxiflipper_design::Text;
use oxiflipper_ports::machine::Chip;
use oxiflipper_rescue::DESCRIPTION;
use oxiflipper_storage::Error;
use oxiflipper_ui::Stays;
use oxiflipper_update::{Files as _, LAST, Part, Problem, Reason, Step};
use oxiflipper_updating::{ASKED, Speed};

use crate::{OnCard, Place, beside, called, described, is_file, look::news_of};

/// Neither of the two texts is longer, in bytes.
pub(crate) const LONGEST: usize = 512;

/// How the last update ended.
#[derive(Clone, PartialEq, Eq, Debug, Default, Stays)]
pub struct Last {
    /// None for a word that this version does not know.
    pub result: Option<Outcome>,
    pub problem: Option<Problem>,
    pub name: Text<40>,
    pub folder: Text<64>,
    /// So many files that the person had changed are in the trash.
    pub thrown: u32,
    /// The package, when it is still there and says or shows what is new.
    pub story: Option<Place>,
    /// Only when it was asked for here.
    pub asked: Option<Asked>,
}

impl Last {
    /// The description of the package that it was about, whether it is still there or not.
    pub fn package(&self) -> Option<Place> {
        let place = Text::<200>::from_format(format_args!("{}/{DESCRIPTION}", self.folder.as_str()));
        Place::whole(place.as_str())
    }
}

/// What is written down as an update is asked for, because nobody knows it after the restart.
#[derive(Clone, PartialEq, Eq, Debug, Default, Stays)]
pub struct Asked {
    pub from: Text<16>,
    /// "2026-12-25 14:30".
    pub date: Text<16>,
    pub by_program: bool,
    /// What the parts were put back for: see [`Word`](crate::Word). It is nothing for an update.
    pub wants: Option<Text<32>>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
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
pub async fn last(card: &mut OnCard<'_, '_>, chip: Chip) -> Result<Option<Last>, Error> {
    let Some(mut last) = ended(card).await? else { return Ok(None) };
    if let Some(place) = last.package()
        && (news_of(card, &place).await?.is_some()
            || pin!(pictures(card, &place, last.asked.is_none(), chip)).await?.is_some())
    {
        last.story = Some(place);
    }
    Ok(Some(last))
}

/// The same without its story.
pub(crate) async fn ended(card: &mut OnCard<'_, '_>) -> Result<Option<Last>, Error> {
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
    // The recovery can have installed another one since.
    last.asked = (is_there && folder.as_str() == last.folder.as_str()).then_some(asked);
    Ok(Some(last))
}

/// The file with the pictures that a package brings, when it brings some. It can have others for whoever did not have
/// Oxiflipper before, and that is when nobody asked for the update here.
pub async fn pictures(
    card: &mut OnCard<'_, '_>,
    place: &Place,
    is_first: bool,
    chip: Chip,
) -> Result<Option<Text<200>>, Error> {
    let name = match pin!(described(card, place, chip)).await {
        Ok((_, Some(description))) if !description.pictures.is_empty() => description.pictures,
        Ok(_) | Err(Error::NotFound) => return Ok(None),
        Err(error) => return Err(error),
    };
    let first = is_first.then_some("firstboot.bin");
    for name in [first, Some(&*name)].into_iter().flatten() {
        let path = beside(place, name);
        if is_file(card, path.as_str()).await? {
            return Ok(Some(path));
        }
    }
    Ok(None)
}

/// How fast this card was the last time that a package was checked on it.
pub async fn known_speed(card: &mut OnCard<'_, '_>) -> Result<Option<Speed>, Error> {
    let mut speed = None;
    fields(card, ASKED, &mut |key, value| {
        if key == "Speed" {
            speed = value.parse().ok().map(Speed);
        }
    })
    .await?;
    Ok(speed)
}

/// What the parts were put back for, and what went wrong, if anything did. It is nothing after an update.
pub async fn put_back_for(card: &mut OnCard<'_, '_>) -> Result<Option<(Text<32>, Option<Reason>)>, Error> {
    let (mut wants, mut reason) = (None, None);
    let (mut asked, mut done) = (Text::<64>::default(), Text::<64>::default());
    fields(card, ASKED, &mut |key, value| match key {
        "Folder" => asked = Text::of(value),
        "For" => wants = Some(Text::of(value)),
        _ => {}
    })
    .await?;
    fields(card, LAST, &mut |key, value| match key {
        "Folder" => done = Text::of(value.trim_end_matches('/')),
        "Reason" => reason = Reason::named(value),
        _ => {}
    })
    .await?;
    Ok(wants.filter(|_| asked.as_str() == done.as_str()).map(|wants| (wants, reason)))
}

/// Gives each field of one of the two texts, and says whether there is such a file. They are ours, and short.
pub(crate) async fn fields(
    card: &mut OnCard<'_, '_>,
    name: &str,
    each: &mut dyn FnMut(&str, &str),
) -> Result<bool, Error> {
    let mut file = match card.open(name).await {
        Err(Error::NotFound) => return Ok(false),
        file => file?,
    };
    let mut text = [0; LONGEST];
    let count = card.read(&mut file, 0, &mut text).await?;
    let text = core::str::from_utf8(&text[..count]).unwrap_or_default();
    for (key, value) in text.lines().filter_map(|line| line.split_once(": ")) {
        each(key, value.trim());
    }
    Ok(true)
}

/// The screen that says how the update went, for the first start after one.
pub async fn screen_after(card: &mut OnCard<'_, '_>) -> Result<&'static str, Error> {
    Ok(if put_back_for(card).await?.is_some() { "parts.done" } else { "update.done" })
}
