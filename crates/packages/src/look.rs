// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::Text;
use oxiflipper_ports::{Missed, PlainFiles, machine::Chip};
use oxiflipper_rescue::{Options, Package as Description, PackageReader};
use oxiflipper_ui::Language;
use oxiflipper_update::Reason;
use oxiflipper_updating::Load;

use crate::{Package, Place, RadioStack, beside, called, card::folder_of, is_file, kilobytes, news_in, path};

/// What a package says about itself, with its description when that is one. Only a card that is not read any more is an
/// error, and all else is in the package.
pub fn described(files: PlainFiles<'_>, place: &Place, chip: Chip) -> Result<(Package, Option<Description>), Missed> {
    let Chip { target, options, radio, .. } = chip;
    let described = describe(files, place, &options)?;
    let mut package = Package::at(place.clone());
    let description = match described {
        Ok((description, has_other_options)) => {
            package.has_other_options = has_other_options;
            package.load = load(files, place, &description);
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
        package.name = Text::of(folder_of(place).rsplit('/').next().unwrap_or_default());
    }
    package.news = news_of(files, place)?;
    Ok((package, description))
}

/// What the files of a package weigh. One that is not there has the check say so.
fn load(files: PlainFiles<'_>, place: &Place, description: &Description) -> Load {
    let names = [&description.firmware, &description.resources, &description.loader, &description.radio.file];
    let mut sizes = [0; 4];
    for (size, name) in sizes.iter_mut().zip(names).filter(|(_, name)| !name.is_empty()) {
        *size = path(beside(place, name).as_str())
            .ok()
            .and_then(|path| files.stat(path).ok())
            .map_or(0, |info| kilobytes(info.size));
    }
    let [firmware, files, loader, radio] = sizes;
    Load { firmware, files, others: loader.saturating_add(radio) }
}

/// The first language that a package says in what is new.
pub fn news_of(files: PlainFiles<'_>, place: &Place) -> Result<Option<Language>, Missed> {
    for language in Language::ALL {
        if is_file(files, beside(place, news_in(language)).as_str())? {
            return Ok(Some(language));
        }
    }
    Ok(None)
}

/// Reads a description, or says what is wrong with it. It also says whether the package expects other option bytes than
/// those that are there.
pub fn describe(
    files: PlainFiles<'_>,
    place: &Place,
    there: &[u8; 128],
) -> Result<Result<(Description, bool), Reason>, Missed> {
    let read = read(files, place)?;
    Ok(read.map(|(package, options)| (package, options.is_some_and(|options| !options.fit(there)))))
}

/// Reads a description, with the option bytes that the package expects.
pub(crate) fn read(
    files: PlainFiles<'_>,
    place: &Place,
) -> Result<Result<(Description, Option<Options>), Reason>, Missed> {
    let mut file = files.open(path(place.as_str())?)?;
    let (mut reader, mut at, mut text) = (PackageReader::new(), 0, [0; 256]);
    loop {
        let count = files.read(&mut file, at, &mut text)?;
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
