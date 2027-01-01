// SPDX-License-Identifier: GPL-3.0-only

use core::ops::ControlFlow;

use oxiflipper_design::Text;
use oxiflipper_ports::{apart, machine::Chip};
use oxiflipper_rescue::{DESCRIPTION, Options, PACKAGES, Package as Description, PackageReader};
use oxiflipper_storage::{Error, Info, Place as InFolder};
use oxiflipper_ui::Language;
use oxiflipper_update::{Files as _, Reason};
use oxiflipper_updating::Load;

use crate::{OnCard, Package, Place, RadioStack, beside, called, is_file, kilobytes, news_in};

/// Finds the packages: in the folder for them, in any folder at the root, where a person may have put one as it came, and
/// at the root itself.
pub enum Walk {
    /// The next is a folder that is here.
    In(&'static str, InFolder),
    /// The next is no folder, and the last there is.
    AtRoot,
    Over,
}

impl Walk {
    pub const START: Self = Self::In(PACKAGES, InFolder::START);

    /// The next description. The place is missing when it is longer than one can be named.
    pub async fn next(&mut self, card: &mut OnCard<'_, '_>) -> Result<Option<Option<Place>>, Error> {
        while let Self::In(folder, place) = *self {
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
            let next = match card.list(folder, place, &mut each).await {
                Err(Error::NotFound | Error::NotAFolder) if !folder.is_empty() => None,
                next => next?,
            };
            *self = match next {
                Some(place) => Self::In(folder, place),
                None if folder.is_empty() => Self::AtRoot,
                None => Self::In("", InFolder::START),
            };
            if let Some(place) = inside
                && is_file(card, place.as_str()).await?
            {
                return Ok(Some(Place::whole(place.as_str())));
            }
        }
        if let Self::AtRoot = self {
            let is_there = is_file(card, DESCRIPTION).await?;
            *self = Self::Over;
            if is_there {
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
    let Chip { target, options, radio, .. } = chip;
    let described = match apart(|| describe(card, place, &options)).await {
        Err(Error::NotFound) => return Err(Error::NotFound),
        described => described?,
    };
    let folder = place.as_str().rsplit_once('/').map_or("", |(folder, _)| folder);
    let mut package = Package::at(place.clone());
    let description = match described {
        Ok((description, has_other_options)) => {
            package.has_other_options = has_other_options;
            package.load = apart(|| load(card, place, &description)).await;
            package.name = called(&description.info);
            package.wrong =
                (target != 0 && description.target != target).then_some(Reason::OtherModel(description.target));
            let brings = description.radio.version;
            if !description.radio.file.is_empty() && radio != Some(brings) {
                package.radio = RadioStack::Stays { there: radio, brings };
            }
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
    package.news = news_of(card, place).await?;
    Ok((package, description))
}

/// What the files of a package weigh. One that is not there has the check say so.
async fn load(card: &mut OnCard<'_, '_>, place: &Place, description: &Description) -> Load {
    let names = [&description.firmware, &description.resources, &description.loader, &description.radio.file];
    let mut sizes = [0; 4];
    for (size, name) in sizes.iter_mut().zip(names).filter(|(_, name)| !name.is_empty()) {
        *size = card.stat(beside(place, name).as_str()).await.map_or(0, |info| kilobytes(info.size));
    }
    let [firmware, files, loader, radio] = sizes;
    Load { firmware, files, others: loader.saturating_add(radio) }
}

/// The first language that a package says in what is new.
pub async fn news_of(card: &mut OnCard<'_, '_>, place: &Place) -> Result<Option<Language>, Error> {
    for language in Language::ALL {
        if is_file(card, beside(place, news_in(language)).as_str()).await? {
            return Ok(Some(language));
        }
    }
    Ok(None)
}

/// Reads a description, or says what is wrong with it. It also says whether the package expects other option bytes than
/// those that are there.
pub async fn describe(
    card: &mut OnCard<'_, '_>,
    place: &Place,
    there: &[u8; 128],
) -> Result<Result<(Description, bool), Reason>, Error> {
    let read = apart(|| read(card, place)).await?;
    Ok(read.map(|(package, options)| (package, options.is_some_and(|options| !options.fit(there)))))
}

/// Reads a description, with the option bytes that the package expects.
pub(crate) async fn read(
    card: &mut OnCard<'_, '_>,
    place: &Place,
) -> Result<Result<(Description, Option<Options>), Reason>, Error> {
    let mut file = card.open(place.as_str()).await?;
    let (mut reader, mut at, mut text) = (PackageReader::new(), 0, [0; 256]);
    loop {
        let count = card.read(&mut file, at, &mut text).await?;
        if count == 0 {
            let options = reader.options().copied();
            return Ok(reader.finish().map(|package| (package, options)).map_err(Reason::from));
        }
        if let Err(unread) = reader.read(&text[..count]) {
            return Ok(Err(unread.into()));
        }
        at += count as u64;
    }
}
