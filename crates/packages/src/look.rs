// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::Text;
use oxiflipper_ports::{Missed, PlainFiles, machine::Chip};
use oxiflipper_rescue::{Package as Description, PackageReader};
use oxiflipper_ui::Language;
use oxiflipper_update::Reason;
use oxiflipper_updating::Load;

use crate::{Package, Place, RadioStack, beside, called, card::folder_of, is_file, kilobytes, news_in, path};

/// What a package says about itself. Only a card that is not read any more is an error, and all else is in the package.
#[inline(never)]
pub fn look_at(files: PlainFiles<'_>, place: &Place, chip: &Chip) -> Result<Package, Missed> {
    let mut reader = PackageReader::new();
    let mut package = Package::at(place.clone());
    match describe(files, place, &mut reader)? {
        Ok(()) => {
            let description = reader.package();
            package.has_other_options = reader.options().is_some_and(|options| !options.fit(&chip.options));
            package.load = load(files, place, description);
            package.name = called(&description.info);
            package.wrong = (chip.target != 0 && description.target != chip.target)
                .then_some(Reason::OtherModel(description.target));
            let brings = description.radio.version;
            if !description.radio.file.is_empty() && chip.radio != Some(brings) {
                package.radio = RadioStack::Stays { there: chip.radio, brings };
            }
        }
        Err(reason) => package.wrong = Some(reason),
    }
    if package.name.as_str().trim().is_empty() {
        package.name = Text::of(folder_of(place).rsplit('/').next().unwrap_or_default());
    }
    package.news = news_of(files, place)?;
    Ok(package)
}

/// What the files of a package weigh. One that is not there has the check say so.
#[inline(never)]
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
#[inline(never)]
pub fn news_of(files: PlainFiles<'_>, place: &Place) -> Result<Option<Language>, Missed> {
    for language in Language::ALL {
        if is_file(files, beside(place, news_in(language)).as_str())? {
            return Ok(Some(language));
        }
    }
    Ok(None)
}

/// Reads a description, or says what is wrong with it. What came of it stays in `reader`, which has to be a new one. It is
/// large, so there is one of it and no copy.
#[inline(never)]
pub fn describe(
    files: PlainFiles<'_>,
    place: &Place,
    reader: &mut PackageReader,
) -> Result<Result<(), Reason>, Missed> {
    let mut file = files.open(path(place.as_str())?)?;
    let mut text = [0; 256];
    let mut at = 0;
    loop {
        let count = files.read(&mut file, at, &mut text)?;
        if count == 0 {
            return Ok(reader.finish().map(|_| ()).map_err(Reason::from));
        }
        if let Err(unread) = reader.read(&text[..count]) {
            return Ok(Err(unread.into()));
        }
        at += count as u64;
    }
}
