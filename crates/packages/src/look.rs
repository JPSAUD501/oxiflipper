// SPDX-License-Identifier: GPL-3.0-only

use core::ops::ControlFlow;

use oxiflipper_design::Text;
use oxiflipper_ports::machine::Chip;
use oxiflipper_rescue::{DESCRIPTION, PACKAGES, Package as Description, PackageReader};
use oxiflipper_storage::{Error, Info, Place as InFolder};
use oxiflipper_update::{Files as _, Reason};

use crate::{OnCard, Package, Place, Radios, beside, called, is_file};

/// What is new, in a file beside the description.
pub const NEWS: [&str; 2] = ["news.en.txt", "news.pt.txt"];

/// Finds the packages: in the folder for them, in any folder at the root, where a person may have put one as it came, and
/// at the root itself.
pub struct Walk {
    folder: Option<&'static str>,
    place: InFolder,
}

impl Walk {
    pub const START: Self = Self { folder: Some(PACKAGES), place: InFolder::START };

    /// The next description. The place is missing when it is longer than one can be named.
    pub async fn next(&mut self, card: &mut OnCard<'_, '_>) -> Result<Option<Option<Place>>, Error> {
        while let Some(folder) = self.folder {
            // A list and an open file take turns with the card, so it goes one name at a time.
            let mut inside = None;
            let mut each = |name: &str, info: Info| {
                if inside.is_some() {
                    return ControlFlow::Break(());
                }
                if info.is_folder && !name.is_empty() && !name.starts_with('.') {
                    let between = if folder.is_empty() { "" } else { "/" };
                    let place = Text::<200>::from_format(format_args!("{folder}{between}{name}/{DESCRIPTION}"));
                    inside = Some(place);
                }
                ControlFlow::Continue(())
            };
            let next = match card.list(folder, self.place, &mut each).await {
                Err(Error::NotFound | Error::NotAFolder) if !folder.is_empty() => None,
                next => next?,
            };
            match next {
                Some(place) => self.place = place,
                None => {
                    (self.folder, self.place) = (if folder.is_empty() { None } else { Some("") }, InFolder::START);
                }
            }
            if let Some(place) = inside
                && is_file(card, place.as_str()).await?
            {
                return Ok(Some(Place::whole(place.as_str())));
            }
            if self.folder.is_none() && is_file(card, DESCRIPTION).await? {
                return Ok(Some(Place::whole(DESCRIPTION)));
            }
        }
        Ok(None)
    }
}

/// What a package says about itself, with its description when that is one. Only a card that is not read any more is an
/// error, and all else is in the package.
pub async fn described(
    card: &mut OnCard<'_, '_>,
    place: &Place,
    chip: Chip,
) -> Result<(Package, Option<Description>), Error> {
    let Chip { target, radio, .. } = chip;
    let described = match describe(card, place).await {
        Err(Error::NotFound) => return Err(Error::NotFound),
        described => described?,
    };
    let folder = place.as_str().rsplit_once('/').map_or("", |(folder, _)| folder);
    let mut package =
        Package { place: place.clone(), name: Text::default(), has_news: false, radios: None, wrong: None };
    let description = match described {
        Ok(description) => {
            package.name = called(&description.info);
            package.wrong =
                (target != 0 && description.target != target).then_some(Reason::OtherModel(description.target));
            package.radios = radio
                .filter(|there| !description.radio.file.is_empty() && *there != description.radio.version)
                .map(|there| Radios { there, brings: description.radio.version });
            Some(description)
        }
        Err(reason) => {
            package.wrong = Some(reason);
            None
        }
    };
    if package.name.as_str().trim().is_empty() {
        package.name = Text::of(folder.rsplit('/').next().unwrap_or_default());
    }
    package.has_news = has_news(card, place).await?;
    Ok((package, description))
}

pub(crate) async fn has_news(card: &mut OnCard<'_, '_>, place: &Place) -> Result<bool, Error> {
    for name in NEWS {
        if is_file(card, beside(place, name).as_str()).await? {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Reads a description, or says what is wrong with it.
pub async fn describe(card: &mut OnCard<'_, '_>, place: &Place) -> Result<Result<Description, Reason>, Error> {
    let mut file = card.open(place.as_str()).await?;
    let (mut reader, mut at, mut text) = (PackageReader::new(), 0, [0; 256]);
    loop {
        let count = card.read(&mut file, at, &mut text).await?;
        if count == 0 {
            return Ok(reader.finish().map_err(Reason::from));
        }
        if let Err(unread) = reader.read(&text[..count]) {
            return Ok(Err(unread.into()));
        }
        at += count as u64;
    }
}
