// SPDX-License-Identifier: GPL-3.0-only

//! What became of an update, for whoever tells the person, and told once.

use oxiflipper_design::Text;
use oxiflipper_ports::{Missed, PlainFiles, but};
use oxiflipper_rescue::{POINTER, PackageReader, State, on_card};
use oxiflipper_storage::Error;
use oxiflipper_update::{LAST, Reason, Step, UNTOLD};
use oxiflipper_updating::ASKED;

use crate::{Last, Outcome, Place, VERSION, bare::fields, card::folder_of, describe, forget, is_file, last, path};

/// Whether the new firmware found what the one of before kept on the device.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Settings {
    Kept,
    /// Something is there that this firmware cannot read, so that is as if it was new.
    Lost,
}

/// How the last update ended, when nobody told the person yet. It says so again at each start until [`told`].
///
/// One that was asked for and that the updater said nothing about is told too. Either it never began, and failed before it
/// read anything, or the card was gone when there was something to say. The journal in the flash knows which.
///
/// No update waits after this. An updater that failed leaves the word for it, and once [`told`] it would be told again.
pub fn untold(files: PlainFiles<'_>, journal: &State, settings: Settings) -> Result<Option<Last>, Missed> {
    let end = end(files, journal, settings)?;
    if end.is_some() {
        forget(files)?;
    }
    Ok(end)
}

fn end(files: PlainFiles<'_>, journal: &State, settings: Settings) -> Result<Option<Last>, Missed> {
    if is_file(files, UNTOLD)? {
        let end = last(files)?;
        let is_whole = end.as_ref().is_some_and(|last| last.result == Some(Outcome::Done) && last.problem.is_none());
        if settings == Settings::Kept || !is_whole {
            return Ok(end);
        }
        // The updater leaves the settings alone, so only the firmware that reads them can say it.
        add(files, &["\nStep: ", Step::Restore.name(), "\nReason: ", Reason::Damaged.name(), "\n"])?;
        return last(files);
    }
    let Some(Waiting { place, is_from_here }) = waiting(files)? else { return Ok(None) };
    let name = name_of(files, &place);
    let folder = folder_of(&place);
    let (result, problem) = match journal {
        State::Files(path) if **path == *place.as_str() => {
            (Outcome::WithoutFiles, Some((Step::Files, Reason::CardRead)))
        }
        // The note stays after an update, so the same package can be there from before. Then this is still the firmware
        // that asked.
        State::Trying(path) if **path == *place.as_str() && !is_from_here => (Outcome::Done, None),
        _ => (Outcome::Failed, Some((Step::Package, Reason::Unknown))),
    };
    let (step, reason) = problem.map_or(("", ""), |(step, reason)| (step.name(), reason.name()));
    save(
        files,
        LAST,
        &[
            "Filetype: Oxiflipper last update\nVersion: 1\nPackage: ",
            name.as_str(),
            "\nFolder: ",
            folder,
            "\nResult: ",
            result.name(),
            "\nStep: ",
            step,
            "\nReason: ",
            reason,
            "\n",
        ],
    )?;
    save(files, UNTOLD, &[])?;
    last(files)
}

/// What the package calls itself. Nothing when that cannot be read.
#[inline(never)]
fn name_of(files: PlainFiles<'_>, place: &Place) -> Text<64> {
    let mut reader = PackageReader::new();
    match describe(files, place, &mut reader) {
        Ok(Ok(())) => Text::of(&reader.package().info),
        _ => Text::default(),
    }
}

/// Adds lines to [`LAST`].
fn add(files: PlainFiles<'_>, lines: &[&str]) -> Result<(), Missed> {
    let (mut file, mut there) = (files.open(path(LAST)?)?, [0; 512]);
    let count = files.read(&mut file, 0, &mut there)?;
    files.save(path(LAST)?, &mut |to| {
        to.write(there[..count].trim_ascii_end())?;
        lines.iter().try_for_each(|part| to.write(part.as_bytes()))
    })
}

fn save(files: PlainFiles<'_>, name: &str, text: &[&str]) -> Result<(), Missed> {
    files.save(path(name)?, &mut |to| text.iter().try_for_each(|part| to.write(part.as_bytes())))
}

/// The person knows how the last update ended.
pub fn told(files: PlainFiles<'_>) -> Result<(), Missed> {
    files.delete(path(UNTOLD)?).or_else(but(Error::NotFound))
}

struct Waiting {
    place: Place,
    /// This firmware asked for it, and not the one that was here before.
    is_from_here: bool,
}

/// The package that was asked for and that no updater took off the card. One that another firmware left is not ours to
/// tell of.
fn waiting(files: PlainFiles<'_>) -> Result<Option<Waiting>, Missed> {
    let mut text = [0; 120];
    let count = match files.open(path(POINTER)?) {
        Err(Missed::Card(Error::NotFound)) => return Ok(None),
        file => files.read(&mut file?, 0, &mut text)?,
    };
    let place = str::from_utf8(&text[..count]).ok().and_then(|text| on_card(text.trim_end())).and_then(Place::whole);
    let Some(place) = place else { return Ok(None) };
    let (mut asked, mut is_from_here) = (None, true);
    fields(files, ASKED, &mut |key, value| match key {
        "Folder" => asked = Some(Text::<96>::of(value)),
        "From" => is_from_here = value == VERSION,
        _ => {}
    })?;
    let folder = folder_of(&place);
    Ok(asked.filter(|asked| asked.as_str() == folder).map(|_| Waiting { place, is_from_here }))
}
