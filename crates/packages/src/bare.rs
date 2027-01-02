// SPDX-License-Identifier: GPL-3.0-only

//! What has to be there when the card has lost the rest of this firmware: it finds the package of this version, leaves word
//! for the updater, and reads afterwards how it went. It is plain code that [waits where it stands](oxiflipper_ports::Here).

use core::{ops::ControlFlow, str};

use oxiflipper_design::Text;
use oxiflipper_ports::{Missed, PlainFiles, PlainSaving, but};
use oxiflipper_rescue::{DESCRIPTION, PACKAGES, POINTER};
use oxiflipper_storage::{Error, Place as InFolder, Stamp};
use oxiflipper_update::{LAST, Reason};
use oxiflipper_updating::ASKED;

use crate::{
    Own, Place, VERSION, Version, Word, beside, called,
    card::{folder_of, joined},
    path, version_of,
};

/// A package of ours as it says it itself.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Said {
    pub name: Text<40>,
    pub version: Option<Version>,
    /// So many bytes its files take on the card. None when one that it names is not there.
    pub needs: Option<u32>,
}

/// Goes through the places where a package can be: the folder for them, any folder at the root, where a person may have put
/// one as it came, and the root itself.
pub enum Walk {
    /// The next is a folder that is here.
    In(&'static str, InFolder),
    /// The next is no folder, and the last there is.
    AtRoot,
    Over,
}

impl Walk {
    pub const START: Self = Self::In(PACKAGES, InFolder::START);

    /// Where the next description would be. Whether there is one is for whoever opens it.
    pub fn next(&mut self, files: PlainFiles<'_>) -> Result<Option<Text<200>>, Missed> {
        while let Self::In(folder, from) = *self {
            // A list and an open file take turns with the card, so it goes one name at a time.
            let mut place = None;
            let between = if folder.is_empty() { "" } else { "/" };
            let next = files.list(path(folder)?, from, &mut |there| {
                if place.is_some() {
                    return ControlFlow::Break(());
                }
                if there.info.is_folder && !there.is_cut && !there.name.starts_with('.') {
                    place = Some(joined(&[folder, between, there.name, "/", DESCRIPTION]));
                }
                ControlFlow::Continue(())
            });
            let next = match next {
                Err(Missed::Card(Error::NotFound | Error::NotAFolder)) if !folder.is_empty() => None,
                next => next?,
            };
            *self = match next {
                Some(from) => Self::In(folder, from),
                None if folder.is_empty() => Self::AtRoot,
                None => Self::In("", InFolder::START),
            };
            if place.is_some() {
                return Ok(place);
            }
        }
        let is_last = matches!(self, Self::AtRoot);
        *self = Self::Over;
        Ok(is_last.then(|| Text::of(DESCRIPTION)))
    }

    /// The same, without those that are too long to be named.
    #[inline(never)] // Or what it needs stays on the stack for whatever is done with one.
    pub fn next_named(&mut self, files: PlainFiles<'_>) -> Result<Option<Place>, Missed> {
        while let Some(place) = self.next(files)? {
            if let Some(place) = Place::whole(place.as_str()) {
                return Ok(Some(place));
            }
        }
        Ok(None)
    }
}

/// The first package of this version, and where it is.
pub fn find(files: PlainFiles<'_>, wanted: Option<Version>) -> Result<Option<(Place, Said)>, Missed> {
    let mut walk = Walk::START;
    while let Some(place) = walk.next_named(files)? {
        if let Some(said) = said(files, &place, wanted)? {
            return Ok(Some((place, said)));
        }
    }
    Ok(None)
}

/// What this one says, when it is of this version, or of any when it is all the same.
#[inline(never)] // As above.
pub fn said(files: PlainFiles<'_>, place: &Place, wanted: Option<Version>) -> Result<Option<Said>, Missed> {
    const KEYS: [&str; 4] = ["Info", "Loader", "Firmware", "Resources"];
    let mut values = [const { Text::<64>::EMPTY }; KEYS.len()];
    fields(files, place.as_str(), &mut |key, value| {
        if let Some(at) = KEYS.iter().position(|wanted| *wanted == key) {
            values[at] = Text::of(value);
        }
    })?;
    let [name, names @ ..] = &values;
    let name = called(name.as_str());
    let version = version_of(name.as_str());
    if version.is_none() || (wanted.is_some() && version != wanted) {
        return Ok(None);
    }
    let mut needs = Some(0);
    // Each has to be there, and the last one is what is unpacked on the card.
    for name in names {
        needs = size(files, place, name.as_str())?.filter(|_| needs.is_some());
    }
    Ok(Some(Said { name, version, needs }))
}

/// How large a file of a package is when it is unpacked: with gzip, its last four bytes say it. None when it is not there.
#[inline(never)] // As above.
pub fn size(files: PlainFiles<'_>, place: &Place, name: &str) -> Result<Option<u32>, Missed> {
    let name = beside(place, name);
    let name = name.as_str();
    let mut file = match path(name).map_err(Missed::from).and_then(|path| files.open(path)) {
        // A package can name anything, and nothing at all.
        Err(Missed::Card(Error::NotFound | Error::NotAFolder | Error::IsAFolder | Error::BadName)) => return Ok(None),
        file => file?,
    };
    let (size, mut last) = (file.size(), [0; 4]);
    if !name.ends_with("gz") {
        return Ok(Some(u32::try_from(size).unwrap_or(u32::MAX)));
    }
    files.read(&mut file, size.saturating_sub(4), &mut last)?;
    Ok(Some(u32::from_le_bytes(last)))
}

/// Gives each field of a text of ours, and says whether there is such a file. A line that is longer than what it reads at
/// once comes in pieces.
#[inline(never)]
pub(crate) fn fields(files: PlainFiles<'_>, name: &str, each: &mut dyn FnMut(&str, &str)) -> Result<bool, Missed> {
    let mut file = match files.open(path(name)?) {
        Ok(file) => file,
        Err(missed) => return but(Error::NotFound)(missed).map(|()| false),
    };
    let (mut at, mut text) = (0, [0; 192]);
    loop {
        let count = files.read(&mut file, at, &mut text)?;
        if count == 0 {
            return Ok(true);
        }
        // Before the end the last line may not be whole yet.
        let end = text[..count].iter().rposition(|byte| *byte == b'\n' && count == text.len());
        let end = end.map_or(count, |end| end + 1);
        for line in text[..end].split(|byte| *byte == b'\n') {
            if let Some((key, value)) = str::from_utf8(line).ok().and_then(|line| line.split_once(':')) {
                each(key, value.trim_ascii());
            }
        }
        at += end as u64;
    }
}

/// What the parts were put back for, and what went wrong, if anything did. It is nothing after an update.
pub fn put_back(files: PlainFiles<'_>) -> Result<Option<(Text<32>, Option<Reason>)>, Missed> {
    let (mut wants, mut reason) = (None, None);
    let (mut asked, mut done) = (Text::<64>::default(), Text::<64>::default());
    fields(files, ASKED, &mut |key, value| match key {
        "Folder" => asked = Text::of(value),
        "For" => wants = Some(Text::of(value)),
        _ => {}
    })?;
    fields(files, LAST, &mut |key, value| match key {
        "Folder" => done = Text::of(value.trim_end_matches('/')),
        "Reason" => reason = Reason::named(value),
        _ => {}
    })?;
    Ok(wants.filter(|_| asked == done).map(|wants| (wants, reason)))
}

/// Writes down which package it is, for the updater, and who asked for it, for the screens after it. What the person set
/// goes to the card too, for the copy that the updater makes before it changes anything.
#[inline(never)] // As above.
pub fn leave(files: PlainFiles<'_>, place: &Place, word: Word<'_>, own: Own<'_>) -> Result<(), Missed> {
    own.leave(files)?;
    let mut speed = word.speed.map(|speed| Text::<16>::from_format(format_args!("{}", speed.0)));
    if speed.is_none() {
        fields(files, ASKED, &mut |key, value| {
            if key == "Speed" {
                speed = Some(Text::of(value));
            }
        })?;
    }
    let folder = folder_of(place);
    let Stamp { year, month, day, hour, minute, .. } = word.date;
    let date = Text::<16>::from_format(format_args!("{year:04}-{month:02}-{day:02} {hour:02}:{minute:02}"));
    // An update that nobody can say more about is still an update.
    let said = files.save(path(ASKED)?, &mut |to| {
        let mut line = |key: &str, value: &str| -> Result<(), Missed> {
            [key, ": ", value, "\n"].iter().try_for_each(|part| to.write(part.as_bytes()))
        };
        line("Filetype", "Oxiflipper asked for an update")?;
        line("Version", "1")?;
        line("Folder", folder)?;
        line("From", VERSION)?;
        line("Date", date.as_str())?;
        line("By", if word.by_program { "program" } else { "person" })?;
        word.wants.map_or(Ok(()), |wants| line("For", wants))?;
        speed.as_ref().map_or(Ok(()), |speed| line("Speed", speed.as_str()))?;
        to.write(word.reader.lines().as_str().as_bytes())?;
        to.write(word.rest.lines().as_str().as_bytes())
    });
    if said == Err(Missed::Stopped) {
        return said;
    }
    let pointer = |to: &mut PlainSaving<'_>| to.write(b"/ext/").and_then(|()| to.write(place.as_str().as_bytes()));
    files.save(path(POINTER)?, &mut { pointer })?;
    let (mut file, mut there) = (files.open(path(POINTER)?)?, [0; 120]);
    let count = files.read(&mut file, 0, &mut there)?;
    if there[..count].strip_prefix(b"/ext/") == Some(place.as_str().as_bytes()) {
        Ok(())
    } else {
        Err(Error::Damaged.into())
    }
}
