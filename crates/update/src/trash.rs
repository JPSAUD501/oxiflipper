// SPDX-License-Identifier: GPL-3.0-only

use core::{fmt::Write, ops::ControlFlow};

use oxiflipper_rescue::{Path, Text};
use oxiflipper_storage::{Error, Info, Place, Stamp};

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

    pub(crate) async fn take<F: Files>(&mut self, files: &mut F, name: &str) -> Result<(), Reason> {
        let bytes = files.stat(name).await.map_err(Reason::reading)?.size;
        let last = match self.last {
            Some(last) => last,
            None => last(files).await?,
        };
        let id = last.checked_add(1).ok_or(Reason::CardWrite)?;
        make_folder(files, FOLDER).await?;

        // The record goes first. One whose thing never came is swept away by whoever empties the trash.
        let (folder, own) = name.rsplit_once('/').unwrap_or(("", name));
        let mut record = Text::<512>::EMPTY;
        let mut write = || {
            let between = if folder.is_empty() { "" } else { "/" };
            write!(record, "Filetype: Oxiflipper trash\nVersion: 1\nName: {own}\nWas in: /ext{between}{folder}\n")?;
            if let Some(Stamp { year, month, day, hour, minute, second }) = self.when {
                writeln!(record, "Deleted: {year} {month} {day} {hour} {minute} {second}")?;
            }
            let by = if self.who.is_some() { "program" } else { "person" };
            write!(record, "By: {by}\nWho: {}\nParts: \n", self.who.unwrap_or_default())
        };
        write().map_err(|_| Reason::CardWrite)?;
        let mut path = Path::EMPTY;
        write!(path, "{FOLDER}/{id}-{bytes}.txt").map_err(|_| Reason::CardWrite)?;
        let mut file = files.create(&path).await.map_err(Reason::writing)?;
        append(files, &mut file, &mut 0, record.as_bytes()).await?;

        path = Path::EMPTY;
        write!(path, "{FOLDER}/{id}").map_err(|_| Reason::CardWrite)?;
        make_folder(files, &path).await?;
        write!(path, "/{own}").map_err(|_| Reason::CardWrite)?;
        files.rename(name, &path).await.map_err(Reason::writing)?;
        self.last = Some(id);
        Ok(())
    }
}

/// The highest number in it. A record alone counts too.
async fn last<F: Files>(files: &mut F) -> Result<u32, Reason> {
    let mut last = 0;
    let mut each = |name: &str, _: Info| {
        let number = name.split_once('-').map_or(name, |(number, _)| number);
        last = last.max(number.parse().unwrap_or(0));
        ControlFlow::Continue(())
    };
    match files.list(FOLDER, Place::START, &mut each).await {
        Ok(_) | Err(Error::NotFound) => Ok(last),
        Err(error) => Err(Reason::reading(error)),
    }
}
