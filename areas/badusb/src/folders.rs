// SPDX-License-Identifier: GPL-3.0-only

//! The folder of the scripts, the one that BadKB had, and which keyboard is kept for one script alone.

use core::ops::ControlFlow;

use oxiflipper_app::Tell;
use oxiflipper_files::{self as text, Change, Data, Line as Written, Update, header};
use oxiflipper_ports::{Files, Folder, Path};
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_storage::{Error, Place};
use oxiflipper_ui::{Area, Kinds, card_code};

use crate::{
    Badusb, FOLDER, OLD_FOLDER,
    job::{SCRIPTS, layout, layout_path, next_layout, read_layout},
    keyboards::LayoutName,
    work::{Folders, Found},
};

const OLD: Folder = Folder::new("badkb");

/// The folder with the layouts, which are no scripts.
const ASSETS: &str = "assets";

/// A field for each script that has a keyboard of its own: "/Demos/notes.txt: pt-BR".
const KEPT: &str = ".oxi.keyboards";
const KEPT_KIND: &str = "Oxiflipper Script Keyboards";

/// A longer line is not read whole.
const LONGEST_LINE: usize = 255;

/// Where a script is in either of the two folders, with the first "/". So it keeps its keyboard when the old folder
/// moves, and no name is taken for a comment.
pub fn place_of(path: &str) -> Option<&str> {
    let place = path.strip_prefix(FOLDER).or_else(|| path.strip_prefix(OLD_FOLDER));
    place.filter(|place| place.starts_with('/'))
}

pub async fn look(mut files: Files<'_>, tell: &Tell<'_, Found>) -> Result<(), ProblemCode> {
    let has_scripts = has_scripts(&mut files, SCRIPTS).await.map_err(card_code)?;
    let has_old = self::has_scripts(&mut files, OLD).await.map_err(card_code)?;
    if !has_scripts {
        // It is there for whoever brings the first script with a computer. A card that takes no folder shows its scripts
        // all the same.
        let _ = files.make_folder(SCRIPTS.itself()).await;
    }
    tell.fact(Found::Folders(Folders { has_scripts, has_old })).await;
    Ok(())
}

/// A folder in it may have some.
async fn has_scripts(files: &mut Files<'_>, folder: Folder) -> Result<bool, Error> {
    let kinds = Kinds::new(Badusb::CARD.files).unwrap_or_default();
    let mut has_one = false;
    let listed = files.list(folder.itself(), Place::START, |listed| {
        let is_one = if listed.info.is_folder { listed.name != ASSETS } else { kinds.have(listed.name) };
        has_one = is_one && !listed.name.starts_with('.');
        if has_one { ControlFlow::Break(()) } else { ControlFlow::Continue(()) }
    });
    match listed.await {
        Ok(_) => Ok(has_one),
        Err(Error::NotFound) => Ok(false),
        Err(error) => Err(error),
    }
}

/// Takes all that BadKB had to the folder of today.
pub async fn bring(mut files: Files<'_>, tell: &Tell<'_, Found>) -> Result<(), ProblemCode> {
    match files.make_folder(SCRIPTS.itself()).await {
        Ok(()) | Err(Error::Exists) => {}
        Err(error) => return Err(card_code(error)),
    }
    drop_same_layouts(&mut files).await.map_err(card_code)?;
    let renamed = oxiflipper_trash::merge(&mut files, OLD_FOLDER, FOLDER).await.map_err(card_code)?;
    tell.fact(Found::Moved { renamed }).await;
    Ok(())
}

/// The firmware of before put the same layouts in both folders, and nobody wants each of them twice.
async fn drop_same_layouts(files: &mut Files<'_>) -> Result<(), Error> {
    let mut from = Some(Place::START);
    while let Some(place) = from {
        let (found, next) = match next_layout(files, OLD, place).await {
            Ok(found) => found,
            Err(Error::NotFound) => return Ok(()),
            Err(error) => return Err(error),
        };
        if let Some((name, true)) = found
            && let Ok(old) = read_layout(files, OLD, name.as_str()).await
            && read_layout(files, SCRIPTS, name.as_str()).await == Ok(old)
        {
            files.delete(OLD.path(layout_path(name.as_str()).as_str())?).await?;
        }
        from = next;
    }
    Ok(())
}

/// The keyboard that is kept for this script, or an empty name.
pub async fn kept(files: &mut Files<'_>, path: &str) -> Result<LayoutName, Error> {
    let Some(place) = place_of(path) else { return Ok(LayoutName::default()) };
    let mut file = match files.open(SCRIPTS.path(KEPT)?).await {
        Ok(file) => file,
        Err(Error::NotFound) => return Ok(LayoutName::default()),
        Err(error) => return Err(error),
    };
    let found = files.read_text(&mut file, text::Place::START, |part| match part.field {
        Some(field) if field.key == place => {
            ControlFlow::Break(field.value.text().ok().and_then(LayoutName::whole).unwrap_or_default())
        }
        _ => ControlFlow::Continue(()),
    });
    Ok(found.await?.break_value().unwrap_or_default())
}

pub async fn assign(
    mut files: Files<'_>,
    path: &str,
    name: &LayoutName,
    tell: &Tell<'_, Found>,
) -> Result<(), ProblemCode> {
    let place = place_of(path).ok_or(ProblemCode::NotFound)?;
    files.stat(Path::named(path).map_err(card_code)?).await.map_err(card_code)?;
    let is_usual = name.as_str().is_empty();
    if !is_usual {
        layout(&mut files, name.as_str()).await.map_err(|_| ProblemCode::Invalid)?;
    }
    if place.len() + ": ".len() + name.as_str().len() > LONGEST_LINE {
        return Err(ProblemCode::TooLong);
    }
    keep(&mut files, place, name).await.map_err(card_code)?;
    tell.fact(Found::Kept(name.clone())).await;
    Ok(())
}

async fn keep(files: &mut Files<'_>, place: &str, name: &LayoutName) -> Result<(), Error> {
    let path = SCRIPTS.path(KEPT)?;
    let value = Data::Text(name.as_str());
    let is_usual = name.as_str().is_empty();
    let mut file = match files.open(path).await {
        Ok(file) => file,
        Err(Error::NotFound) if is_usual => return Ok(()),
        Err(Error::NotFound) => {
            let mut saving = files.save(path).await?;
            saving.write_text(header(KEPT_KIND, 1).into_iter().chain([Written::Field(place, value)])).await?;
            return saving.finish().await;
        }
        Err(error) => return Err(error),
    };
    let mut update = Update::new([(place, if is_usual { Change::Remove } else { Change::Set(value) })]);
    let scanned = files.read_text(&mut file, text::Place::START, |part| {
        update.scan(&part);
        ControlFlow::<()>::Continue(())
    });
    scanned.await?.is_continue();
    let mut saving = files.save(path).await?;
    saving.write_pieces(&mut file, &mut update.pieces()).await?;
    saving.finish().await
}
