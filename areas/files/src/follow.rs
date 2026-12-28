// SPDX-License-Identifier: GPL-3.0-only

//! What an area keeps about a file in a list of its own, by the path of the file. Files is where a file gets another name,
//! so it takes these lists along, for all areas.

use core::ops::ControlFlow;

use oxiflipper_design::Line;
use oxiflipper_files::{Change, Data, Place, Update};
use oxiflipper_ports::{Files, Path};
use oxiflipper_storage::Error;

use crate::names::is_in;

/// A field for each thing in a folder that has something of its own: "/Demos/notes.txt: pt-BR".
struct List {
    path: &'static str,
    folder: &'static str,
}

const LISTS: [List; 1] = [List { path: "/ext/badusb/.oxi.keyboards", folder: "/ext/badusb" }];

/// What was at `from`, with all that is in it, is at `to` now, or nowhere.
pub async fn goes(files: &mut Files<'_>, from: &str, to: Option<&str>) -> Result<(), Error> {
    if to == Some(from) {
        return Ok(());
    }
    for list in LISTS {
        // A list has a line for few files, so one is written at a time.
        while let Some((place, value)) = list.find(files, from).await? {
            let rest = place.as_str().strip_prefix(list.key(from).unwrap_or_default()).unwrap_or_default();
            let now = to.and_then(|to| list.key(to)).map(|to| Line::from_format(format_args!("{to}{rest}")));
            let now = now.as_ref().map(|now| (now.as_str(), Change::Set(Data::Text(value.as_str()))));
            let old = (place.as_str(), Change::Remove);
            // Twice the same change when it is nowhere, because the second one finds nothing.
            list.write(files, Update::new([old, now.unwrap_or(old)])).await?;
        }
    }
    Ok(())
}

impl List {
    /// What the list calls something that is in its folder, or the folder itself.
    fn key<'p>(&self, path: &'p str) -> Option<&'p str> {
        path.strip_prefix(self.folder).filter(|key| key.is_empty() || key.starts_with('/'))
    }

    /// The first field for this path or for something in it.
    async fn find(&self, files: &mut Files<'_>, path: &str) -> Result<Option<(Line, Line)>, Error> {
        let Some(key) = self.key(path).filter(|key| !key.is_empty()) else { return Ok(None) };
        let mut list = match files.open(Path::named(self.path)?).await {
            Ok(list) => list,
            Err(Error::NotFound) => return Ok(None),
            Err(error) => return Err(error),
        };
        let found = files.read_text(&mut list, Place::START, |part| match part.field {
            Some(field) if is_in(field.key, key) => match (Line::whole(field.key), field.value.text().map(Line::whole))
            {
                (Some(key), Ok(Some(value))) => ControlFlow::Break((key, value)),
                _ => ControlFlow::Continue(()),
            },
            _ => ControlFlow::Continue(()),
        });
        Ok(found.await?.break_value())
    }

    async fn write(&self, files: &mut Files<'_>, mut update: Update<'_, 2>) -> Result<(), Error> {
        let path = Path::named(self.path)?;
        let mut list = files.open(path).await?;
        let scanned = files.read_text(&mut list, Place::START, |part| {
            update.scan(&part);
            ControlFlow::<()>::Continue(())
        });
        scanned.await?.is_continue();
        let mut saving = files.save(path).await?;
        saving.write_pieces(&mut list, &mut update.pieces()).await?;
        saving.finish().await
    }
}
