// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::Text;
use oxiflipper_ports::{Missed, PlainFiles};
use oxiflipper_rescue::{DESCRIPTION, PackageReader};
use oxiflipper_storage::Error;
use oxiflipper_ui::Stays;
use oxiflipper_update::{LAST, Part, Problem, Reason, Step};
use oxiflipper_updating::{ASKED, Speed};

use crate::{Place, bare::fields, beside, called, card::joined, describe, is_file, news_of};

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
        Place::whole(joined::<200>(&[self.folder.as_str(), "/", DESCRIPTION]).as_str())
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
#[inline(never)]
pub fn last(files: PlainFiles<'_>) -> Result<Option<Last>, Missed> {
    let mut last = Last::default();
    let (mut step, mut reason, mut part, mut percent) = (None, None, None, 0);
    let is_there = fields(files, LAST, &mut |key, value| match key {
        "Package" => last.name = called(value),
        "Folder" => last.folder = Text::of(value.trim_end_matches('/')),
        "Result" => last.result = Outcome::named(value),
        "Step" => step = Step::named(value),
        "Reason" => reason = Reason::named(value),
        "File" => part = Part::named(value),
        "Percent" => percent = value.parse().unwrap_or(0),
        "In the trash" => last.thrown = value.parse().unwrap_or(0),
        _ => {}
    })?;
    if !is_there {
        return Ok(None);
    }
    last.problem = step.zip(reason).map(|(step, reason)| Problem { step, reason, part, percent });
    let (mut asked, mut folder) = (Asked::default(), Text::<64>::default());
    let is_there = fields(files, ASKED, &mut |key, value| match key {
        "Folder" => folder = Text::of(value),
        "From" => asked.from = Text::of(value),
        "Date" => asked.date = Text::of(value),
        "By" => asked.by_program = value == "program",
        "For" => asked.wants = Some(Text::of(value)),
        _ => {}
    })?;
    // The recovery can have installed another one since.
    last.asked = (is_there && folder == last.folder).then_some(asked);
    if let Some(place) = last.package()
        && (news_of(files, &place)?.is_some() || pictures(files, &place, last.asked.is_none())?.is_some())
    {
        last.story = Some(place);
    }
    Ok(Some(last))
}

/// The file with the pictures that a package brings, when it brings some. It can have others for whoever did not have
/// Oxiflipper before, and that is when nobody asked for the update here.
#[inline(never)]
pub fn pictures(files: PlainFiles<'_>, place: &Place, is_first: bool) -> Result<Option<Text<200>>, Missed> {
    let usual = named_pictures(files, place)?;
    let Some(path) = &usual else { return Ok(None) };
    if is_first {
        let first = beside(place, "firstboot.bin");
        if is_file(files, first.as_str())? {
            return Ok(Some(first));
        }
    }
    Ok(if is_file(files, path.as_str())? { usual } else { None })
}

/// Those that the description names, whether they are there or not.
#[inline(never)]
fn named_pictures(files: PlainFiles<'_>, place: &Place) -> Result<Option<Text<200>>, Missed> {
    let mut reader = PackageReader::new();
    match describe(files, place, &mut reader) {
        Ok(Ok(())) => {}
        Ok(Err(_)) | Err(Missed::Card(Error::NotFound)) => return Ok(None),
        Err(missed) => return Err(missed),
    }
    let name = &reader.package().pictures;
    Ok((!name.is_empty()).then(|| beside(place, name)))
}

/// How fast this card was the last time that a package was checked on it.
pub fn known_speed(files: PlainFiles<'_>) -> Result<Option<Speed>, Missed> {
    let mut speed = None;
    fields(files, ASKED, &mut |key, value| {
        if key == "Speed" {
            speed = value.parse().ok().map(Speed);
        }
    })?;
    Ok(speed)
}
