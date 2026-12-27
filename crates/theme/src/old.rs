// SPDX-License-Identifier: GPL-3.0-only

use core::ops::ControlFlow;

use oxiflipper_design::Text;
use oxiflipper_packs::is_name;
use oxiflipper_ports::{Files, Folder};
use oxiflipper_storage::{Error, Place};

use crate::{THEMES, ThemeName};

const OLD_THEMES: Folder = Folder::new("dolphin_custom");

/// Themes were in another folder in the first versions of Momentum. Each comes to where they are now, unless there is one
/// with that name. Whoever starts the card calls this, and the card has nothing half done if it is dropped.
pub async fn move_old(files: &mut Files<'_>) -> Result<(), Error> {
    let mut from = Some(Place::START);
    while let Some(place) = from {
        let mut name: Option<ThemeName> = None;
        let listing = files.list(OLD_THEMES.itself(), place, |listed| {
            if name.is_some() {
                return ControlFlow::Break(());
            }
            if listed.info.is_folder && !listed.is_cut && is_name(listed.name) {
                name = Text::whole(listed.name);
            }
            ControlFlow::Continue(())
        });
        from = match listing.await {
            Ok(next) => next,
            Err(Error::NotFound) => return Ok(()),
            Err(error) => return Err(error),
        };
        let Some(name) = name else { continue };
        match files.make_folder(THEMES.itself()).await {
            Ok(()) | Err(Error::Exists) => {}
            Err(error) => return Err(error),
        }
        match files.rename(OLD_THEMES.path(name.as_str())?, THEMES.path(name.as_str())?).await {
            Ok(()) | Err(Error::Exists) => {}
            Err(error) => return Err(error),
        }
    }
    Ok(())
}
