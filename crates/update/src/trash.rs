// SPDX-License-Identifier: GPL-3.0-only

use core::ops::ControlFlow;

use oxiflipper_rescue::{Digits, Path, Text};
use oxiflipper_storage::{Error, Info, Place, Stamp, split_path};

use crate::{Files, Reason, files::make_folder, settings::append};

/// Where a file goes that came with a firmware and that the person changed.
const FOLDER: &str = ".trash";

/// The trash of the card, where a person looks for what was deleted, and gets it back. It is as `crates/trash` makes it,
/// which needs more than there is while an update goes on: a thing has a folder with its number, and beside it a record
/// that says where it was.
#[derive(Clone, Copy, Debug)]
pub struct Trash<'a> {
    /// The program that throws things away, by its name, or none when the person does.
    pub who: Option<&'a str>,
    /// None when nobody knows the time.
    pub when: Option<Stamp>,
    last: Option<u32>,
}

impl<'a> Trash<'a> {
    pub const fn new(who: Option<&'a str>, when: Option<Stamp>) -> Self {
        Self { who, when, last: None }
    }

    #[inline(never)]
    pub(crate) fn take(&mut self, files: &mut dyn Files, name: &str) -> Result<(), Reason> {
        let bytes = files.stat(name).map_err(Reason::reading)?.size;
        let last = match self.last {
            Some(last) => last,
            None => last(files)?,
        };
        let id = last.checked_add(1).ok_or(Reason::CardWrite)?;
        make_folder(files, FOLDER)?;

        // The record goes first. One whose thing never came is swept away by whoever empties the trash.
        let (folder, own) = split_path(name).ok_or(Reason::CardWrite)?;
        let record = self.record(folder, own).ok_or(Reason::CardWrite)?;
        let (id_digits, bytes) = (Digits::of(id), Digits::of(bytes.try_into().unwrap_or(u32::MAX)));
        let path = Path::of(&[FOLDER, "/", &id_digits, "-", &bytes, ".txt"]).ok_or(Reason::CardWrite)?;
        let mut file = files.create(&path).map_err(Reason::writing)?;
        append(files, &mut file, &mut 0, record.as_bytes())?;

        let path = Path::of(&[FOLDER, "/", &id_digits]).ok_or(Reason::CardWrite)?;
        make_folder(files, &path)?;
        let path = Path::of(&[&path, "/", own]).ok_or(Reason::CardWrite)?;
        files.rename(name, &path).map_err(Reason::writing)?;
        self.last = Some(id);
        Ok(())
    }

    fn record(&self, folder: &str, name: &str) -> Option<Text<512>> {
        let mut record = Text::EMPTY;
        record.field("Filetype", &["Oxiflipper trash"])?;
        record.field("Version", &["1"])?;
        record.field("Name", &[name])?;
        record.field("Was in", &["/ext", if folder.is_empty() { "" } else { "/" }, folder])?;
        if let Some(Stamp { year, month, day, hour, minute, second }) = self.when {
            let [month, day, hour, minute, second] =
                [month, day, hour, minute, second].map(|part| Digits::of(part.into()));
            let year = Digits::of(year.into());
            record.field("Deleted", &[&year, " ", &month, " ", &day, " ", &hour, " ", &minute, " ", &second])?;
        }
        record.field("By", &[if self.who.is_some() { "program" } else { "person" }])?;
        record.field("Who", &[self.who.unwrap_or_default()])?;
        record.field("Parts", &[])?;
        Some(record)
    }
}

/// The highest number in it. A record alone counts too.
fn last(files: &mut dyn Files) -> Result<u32, Reason> {
    let mut last = 0;
    let mut each = |name: &str, _: Info| {
        let number = name.split_once('-').map_or(name, |(number, _)| number);
        last = last.max(number.parse().unwrap_or(0));
        ControlFlow::Continue(())
    };
    match files.list(FOLDER, Place::START, &mut each) {
        Ok(_) | Err(Error::NotFound) => Ok(last),
        Err(error) => Err(Reason::reading(error)),
    }
}
