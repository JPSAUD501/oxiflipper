// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_modules::{FOLDER, HEADER, Manifest, origin};
use oxiflipper_rescue::Path;
use oxiflipper_storage::Error;

use crate::{Files, LIST, Reason};

/// Whether the files that came with this firmware are on the card, for whoever tells the person that they are missing. It
/// looks at the list and at the start of each part, which is quick enough for each time that a card goes in. What the
/// person changed or took away of the rest is for [`repair_files`](crate::repair_files), and whether a part is whole is
/// for who loads it.
pub async fn has_files<F: Files>(files: &mut F, manifest: &Manifest) -> Result<bool, Reason> {
    if !is_there(files.stat(LIST).await)? {
        return Ok(false);
    }
    for part in manifest.modules {
        let path = Path::of(&[FOLDER, "/", part.name, ".mod"]).ok_or(Reason::CardRead)?;
        let mut file = match files.open(&path).await {
            Ok(file) => file,
            error => return is_there(error),
        };
        let mut start = [0; HEADER];
        let count = files.read(&mut file, 0, &mut start).await.map_err(Reason::reading)?;
        let size = HEADER as u64 + u64::from(part.image) + u64::from(part.moves);
        let is_ours = count == HEADER && origin(&start).is_some_and(|(build, _)| build == manifest.build);
        if !is_ours || file.size() != size {
            return Ok(false);
        }
    }
    Ok(true)
}

fn is_there<T>(found: Result<T, Error>) -> Result<bool, Reason> {
    match found {
        Ok(_) => Ok(true),
        Err(Error::NotFound | Error::NotAFolder | Error::IsAFolder) => Ok(false),
        Err(error) => Err(Reason::reading(error)),
    }
}
