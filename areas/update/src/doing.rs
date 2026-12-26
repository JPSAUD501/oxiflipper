// SPDX-License-Identifier: GPL-3.0-only

//! Does what the screens want done, with the ports of the device.

use core::{cell::Cell, ops::ControlFlow};

use oxiflipper_app::Tell;
use oxiflipper_design::Text;
use oxiflipper_files::Place as Start;
use oxiflipper_modules::Listed;
use oxiflipper_ports::{
    Battery, Card, Clock, Files, Folder, Path, Permit, Stop,
    machine::{Chip, Machine},
};
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_rescue::{DESCRIPTION, PACKAGES, Package as Description, PackageReader};
use oxiflipper_storage::{Error, File, Info, Place as InFolder};
use oxiflipper_ui::{Ending, Language, card_code};
use oxiflipper_update::{self as update, Files as _, Reason, Workspace, save_settings};
use oxiflipper_updating::{ASKED, Load, Speed};

use crate::{
    packages::{Package, Place, Radios, called, news_in},
    work::{Found, Work},
};

mod install;
mod look;
mod repair;
mod restore;

pub use install::install;
pub use look::look;
pub(crate) use repair::MOST_CHANGED;
pub use repair::repair;
pub use restore::restore;

/// Where the copies of the settings are.
const BACKUPS: Folder = Folder::new("backup");

/// The parts of the device that this needs.
#[derive(Clone, Copy)]
pub struct Ports<'p> {
    pub card: &'p dyn Card,
    pub clock: &'p dyn Clock,
    pub battery: &'p dyn Battery,
    pub machine: &'p dyn Machine,
    /// The parts of this firmware that are on the card.
    pub parts: &'p [Listed],
}

/// Who asked, and what shows that they may.
#[derive(Clone, Copy)]
pub struct Asker<'p> {
    /// None for what only reads.
    pub permit: Option<&'p dyn Permit>,
    pub is_program: bool,
}

/// Does a work to its end, or until it is told to stop. There is one [`Workspace`], and it is lent for as long as this
/// goes on. A device that has no room for all of this at once takes the one of the four
/// that has the screen which wants it.
pub async fn work(
    work: &Work,
    ports: Ports<'_>,
    asker: Asker<'_>,
    space: &mut Workspace,
    stop: &Stop,
    tell: &Tell<'_, Found>,
) -> Ending {
    match work {
        Work::Look
        | Work::Describe { .. }
        | Work::News { .. }
        | Work::Last
        | Work::Page { .. }
        | Work::Backups
        | Work::Save { .. } => look(work, ports, asker, stop, tell).await,
        Work::WaitForCable | Work::Check { .. } | Work::Install { .. } | Work::Recovery(_) => {
            install(work, ports, asker, space, stop, tell).await
        }
        Work::Restore { .. } => restore(work, ports, asker, space, stop, tell).await,
        Work::Repair { .. } => repair(work, ports, asker, space, stop, tell).await,
    }
}

/// Goes on until it is done or told to stop, when the one who asked may.
async fn until<T, F: Future<Output = Result<T, ProblemCode>>>(
    work: &Work,
    asker: Asker<'_>,
    stop: &Stop,
    begin: impl FnOnce() -> F,
) -> Result<T, Ending> {
    if work.needs_permit() && asker.permit.is_none() {
        return Err(Ending::Failed(ProblemCode::Refused));
    }
    match stop.race(begin).await {
        Err(_) => Err(Ending::Stopped),
        Ok(done) => done.map_err(Ending::Failed),
    }
}

impl Work {
    fn needs_permit(&self) -> bool {
        use oxiflipper_protocol::oxi::Effect;
        oxiflipper_ui::Work::effect(self) > Effect::Listens
    }
}

/// Finds the packages: in the folder for them, in any folder at the root, where a person may have put one as it came, and
/// at the root itself.
struct Walk {
    folder: Option<&'static str>,
    place: InFolder,
}

impl Walk {
    const START: Self = Self { folder: Some(PACKAGES), place: InFolder::START };

    /// The next description. The place is missing when it is longer than one can be named.
    async fn next(&mut self, card: &mut OnCard<'_, '_>) -> Result<Option<Option<Place>>, Error> {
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

async fn is_file(card: &mut OnCard<'_, '_>, path: &str) -> Result<bool, Error> {
    match card.stat(path).await {
        Ok(info) => Ok(!info.is_folder),
        Err(Error::NotFound | Error::NotAFolder | Error::BadName) => Ok(false),
        Err(error) => Err(error),
    }
}

/// What a package says about itself, for the screens and as it is. Only a card that is not read any more is an error, and
/// all else is in the package.
async fn described(
    card: &mut OnCard<'_, '_>,
    place: &Place,
    ports: Ports<'_>,
) -> Result<(Package, Option<Description>), Error> {
    let Chip { target, options, .. } = ports.machine.chip();
    let described = match describe(card, place, &options).await {
        Err(Error::NotFound) => return Err(Error::NotFound),
        described => described?,
    };
    let folder = place.as_str().rsplit_once('/').map_or("", |(folder, _)| folder);
    let mut package = Package::at(place.clone());
    match &described {
        Ok((description, has_other_options)) => {
            package.has_other_options = *has_other_options;
            package.load = load(card, place, description).await;
            package.name = called(&description.info);
            package.wrong =
                (target != 0 && description.target != target).then_some(Reason::OtherModel(description.target));
            package.radios = ports
                .machine
                .chip()
                .radio
                .filter(|there| !description.radio.file.is_empty() && *there != description.radio.version)
                .map(|there| Radios { there, brings: description.radio.version });
        }
        Err(reason) => package.wrong = Some(*reason),
    }
    if package.name.as_str().trim().is_empty() {
        package.name = Text::of(folder.rsplit('/').next().unwrap_or_default());
    }
    package.news = news_of(card, place).await?;
    Ok((package, described.ok().map(|(description, _)| description)))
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

/// How fast this card was the last time that a package was checked on it.
async fn known_speed(card: &mut OnCard<'_, '_>) -> Result<Option<Speed>, ProblemCode> {
    let mut speed = None;
    fields(card, ASKED, &mut |key, value| {
        if key == "Speed" {
            speed = value.parse().ok().map(Speed);
        }
    })
    .await?;
    Ok(speed)
}

/// Gives each field of a small text, and says whether there is such a file.
async fn fields(card: &mut OnCard<'_, '_>, name: &str, each: &mut dyn FnMut(&str, &str)) -> Result<bool, ProblemCode> {
    let mut file = match card.open(name).await {
        Err(Error::NotFound) => return Ok(false),
        file => file.map_err(card_code)?,
    };
    let flow = card.files.read_text(&mut file, Start::START, |part| {
        if let Some(field) = part.field.filter(|_| part.is_first) {
            each(field.key, field.value.beginning().trim());
        }
        ControlFlow::<()>::Continue(())
    });
    let _ = flow.await.map_err(card_code)?;
    Ok(true)
}

/// The first language that a package says in what is new.
async fn news_of(card: &mut OnCard<'_, '_>, place: &Place) -> Result<Option<Language>, Error> {
    for language in Language::ALL {
        if is_file(card, beside(place, news_in(language)).as_str()).await? {
            return Ok(Some(language));
        }
    }
    Ok(None)
}

/// Also whether it expects other option bytes than those that are there.
async fn describe(
    card: &mut OnCard<'_, '_>,
    place: &Place,
    there: &[u8; 128],
) -> Result<Result<(Description, bool), Reason>, Error> {
    let mut file = card.open(place.as_str()).await?;
    let (mut reader, mut at, mut text) = (PackageReader::new(), 0, [0; 256]);
    loop {
        let count = card.read(&mut file, at, &mut text).await?;
        if count == 0 {
            let has_other_options = reader.options().is_some_and(|options| !options.fit(there));
            return Ok(reader.finish().map(|package| (package, has_other_options)).map_err(Reason::from));
        }
        if let Err(unread) = reader.read(&text[..count]) {
            return Ok(Err(unread.into()));
        }
        at += count as u64;
    }
}

fn kilobytes(bytes: u64) -> u32 {
    u32::try_from(bytes.div_ceil(1024)).unwrap_or(u32::MAX)
}

fn beside(place: &Place, name: &str) -> Text<200> {
    match place.as_str().rsplit_once('/') {
        Some((folder, _)) => Text::from_format(format_args!("{folder}/{name}")),
        None => Text::of(name),
    }
}

/// Saves the settings, never over a file that is there, and gives where they are.
async fn save(card: &mut OnCard<'_, '_>, to: Option<&Place>, ports: Ports<'_>) -> Result<(Place, u32), ProblemCode> {
    let place = match to {
        Some(place) if is_file(card, place.as_str()).await.map_err(card_code)? => return Err(ProblemCode::Exists),
        Some(place) => place.clone(),
        None => {
            match card.files.make_folder(BACKUPS.itself()).await {
                Ok(()) | Err(Error::Exists) => {}
                Err(error) => return Err(card_code(error)),
            }
            let now = ports.clock.date();
            let mut number = 1;
            loop {
                let (year, month, day) = (now.year, now.month, now.day);
                let place = if number == 1 {
                    Text::from_format(format_args!("backup/settings-{year:04}-{month:02}-{day:02}.tar"))
                } else {
                    Text::from_format(format_args!("backup/settings-{year:04}-{month:02}-{day:02} ({number}).tar"))
                };
                if !is_file(card, place.as_str()).await.map_err(card_code)? {
                    break place;
                }
                number += 1;
            }
        }
    };
    let bytes = save_settings(card, place.as_str(), is_private, &mut [0; 512]).await.map_err(code_of)?;
    Ok((place, u32::try_from(bytes).unwrap_or(u32::MAX)))
}

/// What is never in a copy: the passcode, the keys, the pairings, and the rights of others.
fn is_private(name: &str) -> bool {
    const WORDS: [&str; 5] = ["passcode", "lock", "keys", "pairing", "rights"];
    // Whole words, because a clock has a lock in it.
    name.split(['.', '_', '-']).any(|part| WORDS.iter().any(|word| part.starts_with(word)))
}

const fn code_of(reason: Reason) -> ProblemCode {
    match reason {
        Reason::NoRoom(_) => ProblemCode::Full,
        Reason::NotWhole | Reason::Damaged => ProblemCode::Invalid,
        _ => ProblemCode::Failed,
    }
}

fn path(rest: &str) -> Result<Path<'_>, Error> {
    Folder::CARD.path(rest)
}

/// The card behind its desk, for what reads and installs packages. It tells how much was read.
struct OnCard<'t, 'p> {
    files: Files<'p>,
    tell: Option<&'t Tell<'t, Found>>,
    total: u64,
    read: Cell<u64>,
}

impl<'t, 'p> OnCard<'t, 'p> {
    const fn new(card: &'p dyn Card, tell: Option<&'t Tell<'t, Found>>) -> Self {
        Self { files: Files::new(card), tell, total: 0, read: Cell::new(0) }
    }

    /// From here on so many bytes will be read, and it tells after each how far it is.
    fn count_to(&mut self, total: u64) {
        (self.total, self.read) = (total, Cell::new(0));
    }
}

impl update::Files for OnCard<'_, '_> {
    async fn open(&mut self, name: &str) -> Result<File, Error> {
        self.files.open(path(name)?).await
    }

    async fn create(&mut self, name: &str) -> Result<File, Error> {
        self.files.create(path(name)?).await
    }

    async fn stat(&mut self, name: &str) -> Result<Info, Error> {
        self.files.stat(path(name)?).await
    }

    async fn read(&mut self, file: &mut File, at: u64, into: &mut [u8]) -> Result<usize, Error> {
        let count = self.files.read(file, at, into).await?;
        if let Some(tell) = self.tell.filter(|_| self.total > 0) {
            let read = self.total.min(self.read.get() + count as u64);
            self.read.set(read);
            tell.progress(kilobytes(read), kilobytes(self.total));
        }
        Ok(count)
    }

    async fn write(&mut self, file: &mut File, at: u64, bytes: &[u8]) -> Result<usize, Error> {
        self.files.write(file, at, bytes).await?;
        Ok(bytes.len())
    }

    async fn list(
        &mut self,
        folder: &str,
        from: InFolder,
        each: &mut dyn FnMut(&str, Info) -> ControlFlow<()>,
    ) -> Result<Option<InFolder>, Error> {
        self.files
            .list(path(folder)?, from, |listed| each(if listed.is_cut { "" } else { listed.name }, listed.info))
            .await
    }

    async fn make_folder(&mut self, name: &str) -> Result<(), Error> {
        self.files.make_folder(path(name)?).await
    }

    async fn delete(&mut self, name: &str) -> Result<(), Error> {
        self.files.delete(path(name)?).await
    }

    async fn rename(&mut self, from: &str, to: &str) -> Result<(), Error> {
        self.files.rename(path(from)?, path(to)?).await
    }

    async fn replace(&mut self, from: &str, to: &str) -> Result<(), Error> {
        self.files.replace(path(from)?, path(to)?).await
    }
}
