// SPDX-License-Identifier: GPL-3.0-only

//! Does what the screens want done, with the ports of the device.

use core::{cell::Cell, ops::ControlFlow};

use oxiflipper_app::Tell;
use oxiflipper_design::Text;
use oxiflipper_files::{Data, Line as FileLine, Place as Start, header};
use oxiflipper_ports::{
    Battery, Card, Clock, Files, Folder, Path, Permit, Slot, Stop,
    machine::{Ask, Chip, Machine, Start as Restart, Whole},
};
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_rescue::{DESCRIPTION, PACKAGES, POINTER, Package as Description, PackageReader};
use oxiflipper_storage::{Error, File, Info, Place as InFolder};
use oxiflipper_ui::{Ending, Language, card_code};
use oxiflipper_update::{
    self as update, Checked, Device, Files as _, LAST, Part, Problem, Reason, Step, Trash, Workspace, check,
    check_files, repair_files, restore_settings, save_settings,
};

use crate::{
    VERSION,
    packages::{Package, Place, Radios, called, version},
    work::{Asked, Found, Last, Outcome, Work},
};

/// Beside the end of the last update: who asked for it, and from where. The updater does not know.
const ASKED: &str = "update/.asked";
/// Where the copies of the settings are.
const BACKUPS: Folder = Folder::new("backup");
/// What is new, in a file beside the description.
const NEWS: [&str; 2] = ["news.en.txt", "news.pt.txt"];
/// With less than this many percent and no cable the power could end in the middle.
const ENOUGH: u8 = 30;
/// Long enough for the last picture to get to the display, which keeps it over the restart.
const LAST_PICTURE: u64 = 500;
/// A device that is still here after this did not start again.
const RESTART: u64 = 5_000;

/// The parts of the device that this needs.
#[derive(Clone, Copy)]
pub struct Ports<'p> {
    pub card: &'p dyn Card,
    pub clock: &'p dyn Clock,
    pub battery: &'p dyn Battery,
    pub machine: &'p dyn Machine,
}

/// Who asked, and what shows that they may.
#[derive(Clone, Copy)]
pub struct Asker<'p> {
    /// None for what only reads.
    pub permit: Option<&'p dyn Permit>,
    pub is_program: bool,
}

/// Does a work to its end, or until it is told to stop. There is one [`Workspace`], and it is lent for as long as this
/// goes on.
pub async fn work(
    work: &Work,
    ports: Ports<'_>,
    asker: Asker<'_>,
    space: &mut Workspace,
    stop: &Stop,
    tell: &Tell<'_, Found>,
) -> Ending {
    if work.needs_permit() && asker.permit.is_none() {
        return Ending::Failed(ProblemCode::Refused);
    }
    let done = match stop.race(|| begin(work, ports, asker, space, tell)).await {
        Err(_) => return Ending::Stopped,
        Ok(Err(code)) => return Ending::Failed(code),
        Ok(Ok(done)) => done,
    };
    let (Some(permit), Next::Restart) = (asker.permit, done) else { return Ending::Done };
    tell.fact(Found::Installing).await;
    ports.clock.sleep(LAST_PICTURE).await;
    // It is gone before there is an answer, or a little after it.
    let whole = Whole::new(ports.machine);
    let _ = match work {
        Work::Bootloader => whole.ask(Ask::Restart(Restart::Recovery), &mut |_, _| {}).await,
        _ => whole.install(permit).await,
    };
    ports.clock.sleep(RESTART).await;
    // Nothing began, so nobody finds an update that waits.
    let _ = OnCard::new(ports.card, None).files.delete(path(POINTER).unwrap_or(Folder::CARD.itself())).await;
    Ending::Failed(ProblemCode::Failed)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Next {
    Nothing,
    Restart,
}

impl Work {
    fn needs_permit(&self) -> bool {
        use oxiflipper_protocol::oxi::Effect;
        oxiflipper_ui::Work::effect(self) > Effect::Listens
    }
}

async fn begin(
    work: &Work,
    ports: Ports<'_>,
    asker: Asker<'_>,
    space: &mut Workspace,
    tell: &Tell<'_, Found>,
) -> Result<Next, ProblemCode> {
    let card = &mut OnCard::new(ports.card, Some(tell));
    match work {
        Work::Look => look(card, ports, tell).await?,
        Work::WaitForCable => {
            while !ports.battery.charge().is_charging {
                ports.clock.sleep(500).await;
            }
        }
        Work::Describe { place } => {
            let package = described(card, place, ports).await.map_err(card_code)?;
            tell.fact(Found::Package(package)).await;
        }
        Work::Check { place } => _ = look_at(card, place, ports, space, tell).await?,
        Work::Install { place, may_be_unsigned } => {
            // Nobody signs a package yet, so all of them need a yes.
            if !may_be_unsigned {
                return Err(ProblemCode::Refused);
            }
            let charge = ports.battery.charge();
            if !charge.is_charging && charge.percent.is_some_and(|percent| percent < ENOUGH) {
                tell.fact(Found::BatteryIsLow).await;
            } else if look_at(card, place, ports, space, tell).await? {
                if let Err(reason) = leave_word(card, place, ports, asker).await {
                    tell.fact(Found::Refused(Step::Package.problem(reason))).await;
                    return Ok(Next::Nothing);
                }
                return Ok(Next::Restart);
            }
        }
        Work::News { place, language } => news(card, place, *language, tell).await?,
        Work::Last => {
            if let Some(last) = last(card).await? {
                tell.fact(Found::Last(last)).await;
            }
        }
        Work::Backups => backups(card, tell).await?,
        Work::Save { to } => {
            let (place, bytes) = save(card, to.as_ref(), ports).await?;
            tell.fact(Found::Saved { place, bytes }).await;
        }
        Work::Restore { from } => {
            card.stat(from.as_str()).await.map_err(card_code)?;
            let (place, bytes) = save(card, None, ports).await?;
            tell.fact(Found::Saved { place, bytes }).await;
            let files = restore_settings(card, from.as_str(), space).await.map_err(|reason| match reason {
                Reason::Damaged | Reason::NotWhole => ProblemCode::Invalid,
                reason => code_of(reason),
            })?;
            tell.fact(Found::Restored { files }).await;
        }
        Work::Repair { replaces } => repair(card, *replaces, ports, space, tell).await?,
        Work::Bootloader => return Ok(Next::Restart),
    }
    Ok(Next::Nothing)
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

async fn look(card: &mut OnCard<'_, '_>, ports: Ports<'_>, tell: &Tell<'_, Found>) -> Result<(), ProblemCode> {
    if is_file(card, LAST).await.map_err(card_code)? {
        tell.fact(Found::HasLast).await;
    }
    let mut walk = Walk::START;
    while let Some(place) = walk.next(card).await.map_err(card_code)? {
        let found = match place {
            Some(place) => Found::Package(described(card, &place, ports).await.map_err(card_code)?),
            None => Found::Unnamed,
        };
        tell.fact(found).await;
    }
    Ok(())
}

/// What a package says about itself. Only a card that is not read any more is an error, and all else is in the package.
async fn described(card: &mut OnCard<'_, '_>, place: &Place, ports: Ports<'_>) -> Result<Package, Error> {
    let target = ports.machine.chip().target;
    let described = match describe(card, place).await {
        Err(Error::NotFound) => return Err(Error::NotFound),
        described => described?,
    };
    let folder = place.as_str().rsplit_once('/').map_or("", |(folder, _)| folder);
    let mut package =
        Package { place: place.clone(), name: Text::default(), has_news: false, radios: None, wrong: None };
    match described {
        Ok(description) => {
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
        Err(reason) => package.wrong = Some(reason),
    }
    if package.name.as_str().trim().is_empty() {
        package.name = Text::of(folder.rsplit('/').next().unwrap_or_default());
    }
    package.has_news = has_news(card, place).await?;
    Ok(package)
}

async fn has_news(card: &mut OnCard<'_, '_>, place: &Place) -> Result<bool, Error> {
    for name in NEWS {
        if is_file(card, beside(place, name).as_str()).await? {
            return Ok(true);
        }
    }
    Ok(false)
}

async fn describe(card: &mut OnCard<'_, '_>, place: &Place) -> Result<Result<Description, Reason>, Error> {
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

/// First what goes into the flash, and then what the archive has for the card.
async fn read_all(
    card: &mut OnCard<'_, '_>,
    place: &Place,
    device: &Device,
    space: &mut Workspace,
) -> Result<Checked, Problem> {
    let mut checked = check(card, place.as_str(), device, &mut space.desk()).await?;
    check_files(card, &mut checked, space).await?;
    Ok(checked)
}

/// Reads all of a package, and tells whether it can be installed.
async fn look_at(
    card: &mut OnCard<'_, '_>,
    place: &Place,
    ports: Ports<'_>,
    space: &mut Workspace,
    tell: &Tell<'_, Found>,
) -> Result<bool, ProblemCode> {
    let package = described(card, place, ports).await.map_err(card_code)?;
    tell.fact(Found::Package(package)).await;
    if let Ok(Ok(description)) = describe(card, place).await {
        let mut total = 0;
        for name in [&description.loader, &description.firmware, &description.radio.file, &description.resources] {
            let path = beside(place, name);
            total += card.stat(path.as_str()).await.map_or(0, |info| info.size);
        }
        card.count_to(total);
    }
    let Chip { target, end, options, radio } = ports.machine.chip();
    let device = Device { target, end, options, radio };
    let problem = match read_all(card, place, &device, space).await {
        Err(problem) => problem,
        Ok(checked) => {
            // Another firmware puts in its files by itself, and looks for the room then.
            let free = Slot::new(ports.card).space().await.map_err(card_code)?.free;
            match checked.room.checked_sub(free).filter(|missing| checked.is_ours && *missing > 0) {
                Some(missing) => Step::Files.problem(Reason::NoRoom(kilobytes(missing))).with(Part::Resources),
                None => {
                    let has_other_options = checked.has_other_options;
                    tell.fact(Found::Fits { kilobytes: kilobytes(checked.room), has_other_options }).await;
                    return Ok(true);
                }
            }
        }
    };
    tell.fact(Found::Refused(problem)).await;
    Ok(false)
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

/// Writes down which package it is, for the updater, and who asked for it, for the screens after it.
async fn leave_word(
    card: &mut OnCard<'_, '_>,
    place: &Place,
    ports: Ports<'_>,
    asker: Asker<'_>,
) -> Result<(), Reason> {
    let failed = |_: Error| Reason::CardWrite;
    let now = ports.clock.date();
    let date = Text::<16>::from_format(format_args!(
        "{:04}-{:02}-{:02} {:02}:{:02}",
        now.year, now.month, now.day, now.hour, now.minute
    ));
    let folder = place.as_str().rsplit_once('/').map_or("", |(folder, _)| folder);
    let [kind, first] = header("Oxiflipper asked for an update", 1);
    let lines = [
        kind,
        first,
        FileLine::Field("Folder", Data::Text(folder)),
        FileLine::Field("From", Data::Text(VERSION)),
        FileLine::Field("Date", Data::Text(date.as_str())),
        FileLine::Field("By", Data::Text(if asker.is_program { "program" } else { "person" })),
    ];
    // An update that nobody can say more about is still an update.
    if let Ok(mut saving) = card.files.save(path(ASKED).map_err(failed)?).await
        && saving.write_text(lines).await.is_ok()
    {
        let _ = saving.finish().await;
    }
    let pointer = Text::<120>::from_format(format_args!("/ext/{}", place.as_str()));
    let mut saving = card.files.save(path(POINTER).map_err(failed)?).await.map_err(failed)?;
    saving.write(pointer.as_str().as_bytes()).await.map_err(failed)?;
    saving.finish().await.map_err(failed)?;
    let (mut file, mut there) = (card.open(POINTER).await.map_err(failed)?, [0; 120]);
    let count = card.read(&mut file, 0, &mut there).await.map_err(|_| Reason::CardRead)?;
    if there[..count] == *pointer.as_str().as_bytes() { Ok(()) } else { Err(Reason::CardWrite) }
}

async fn news(
    card: &mut OnCard<'_, '_>,
    place: &Place,
    language: Language,
    tell: &Tell<'_, Found>,
) -> Result<(), ProblemCode> {
    let [english, portuguese] = NEWS;
    let first = if language == Language::Portuguese { portuguese } else { english };
    let mut file = match card.open(beside(place, first).as_str()).await {
        Err(Error::NotFound) => card.open(beside(place, english).as_str()).await.map_err(card_code)?,
        file => file.map_err(card_code)?,
    };
    let mut from = Start::START;
    loop {
        // One line at a time, because telling it can wait for whoever looks.
        let mut line = None;
        let flow = card.files.read_text(&mut file, from, |part| {
            let text = core::str::from_utf8(part.raw).unwrap_or_default();
            line =
                Some((Text::of(text), Start { offset: part.end(), line: part.place.line + u32::from(part.is_last) }));
            ControlFlow::Break(())
        });
        let _ = flow.await.map_err(card_code)?;
        let Some((text, next)) = line.filter(|(_, next)| next.offset > from.offset) else { return Ok(()) };
        tell.fact(Found::Text(text)).await;
        from = next;
    }
}

/// How the last update ended, or nothing when there was none.
async fn last(card: &mut OnCard<'_, '_>) -> Result<Option<Last>, ProblemCode> {
    let mut last = Last::default();
    let (mut step, mut reason, mut part, mut percent) = (None, None, None, 0);
    let is_there = fields(card, LAST, &mut |key, value| match key {
        "Package" => last.name = called(value),
        "Folder" => last.folder = Text::of(value.trim_end_matches('/')),
        "Result" => last.result = Outcome::named(value),
        "Step" => step = Step::named(value),
        "Reason" => reason = Reason::named(value),
        "File" => part = Part::named(value),
        "Percent" => percent = value.parse().unwrap_or(0),
        "In the trash" => last.thrown = value.parse().unwrap_or(0),
        _ => {}
    })
    .await?;
    if !is_there {
        return Ok(None);
    }
    last.problem = step.zip(reason).map(|(step, reason)| Problem { step, reason, part, percent });
    let (mut asked, mut folder) = (Asked::default(), Text::<64>::default());
    let is_there = fields(card, ASKED, &mut |key, value| match key {
        "Folder" => folder = Text::of(value),
        "From" => asked.from = Text::of(value),
        "Date" => asked.date = Text::of(value),
        "By" => asked.by_program = value == "program",
        _ => {}
    })
    .await?;
    let place =
        Place::whole(beside(&Text::from_format(format_args!("{}/", last.folder.as_str())), DESCRIPTION).as_str());
    if let Some(place) = place
        && has_news(card, &place).await.map_err(card_code)?
    {
        last.news = Some(place);
    }
    // The recovery can have installed another one since.
    last.asked = (is_there && folder.as_str() == last.folder.as_str()).then_some(asked);
    Ok(Some(last))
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

async fn backups(card: &mut OnCard<'_, '_>, tell: &Tell<'_, Found>) -> Result<(), ProblemCode> {
    let mut next = Some(InFolder::START);
    while let Some(place) = next {
        let mut found = None;
        let mut each = |name: &str, info: Info| {
            if found.is_some() {
                return ControlFlow::Break(());
            }
            found = name.strip_suffix(".tar").filter(|_| !info.is_folder).and_then(Text::whole);
            ControlFlow::Continue(())
        };
        next = match card.list("backup", place, &mut each).await {
            Err(Error::NotFound) => None,
            next => next.map_err(card_code)?,
        };
        if let Some(name) = found {
            tell.fact(Found::Backup(name)).await;
        }
    }
    Ok(())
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
    ["passcode", "lock", "keys", "pairing", "rights"].iter().any(|word| name.contains(word))
}

async fn repair(
    card: &mut OnCard<'_, '_>,
    replaces: bool,
    ports: Ports<'_>,
    space: &mut Workspace,
    tell: &Tell<'_, Found>,
) -> Result<(), ProblemCode> {
    let mut walk = Walk::START;
    let archive = loop {
        let place = walk.next(card).await.map_err(card_code)?.ok_or(ProblemCode::NotFound)?;
        let Some(place) = place else { continue };
        let package = described(card, &place, ports).await.map_err(card_code)?;
        if package.wrong.is_none()
            && package.version().is_some()
            && package.version() == version(VERSION)
            && let Ok(description) = describe(card, &place).await.map_err(card_code)?
            && !description.resources.is_empty()
        {
            break beside(&place, &description.resources);
        }
    };
    let size = card.stat(archive.as_str()).await.map_err(card_code)?.size;
    // The archive is read once, and then what is on the card. The last four bytes of an archive of gzip are how large it
    // is unpacked.
    let (mut file, mut last) = (card.open(archive.as_str()).await.map_err(card_code)?, [0; 4]);
    card.read(&mut file, size.saturating_sub(4), &mut last).await.map_err(card_code)?;
    card.count_to(size + if archive.as_str().ends_with("gz") { u32::from_le_bytes(last).into() } else { size });

    let mut names: [Option<Place>; MOST_CHANGED] = Default::default();
    let mut count = 0;
    let mut changed = |name: &str| {
        if let Some(place) = names.get_mut(count) {
            *place = Some(Text::of(name));
        }
        count += 1;
    };
    let mut trash = Trash::new(None, Some(ports.clock.date()));
    let trash = replaces.then_some(&mut trash);
    let repaired = repair_files(card, archive.as_str(), &[], trash, space, &mut changed).await;
    let repaired = repaired.map_err(|problem| match problem.reason {
        Reason::Damaged | Reason::NotWhole => ProblemCode::Invalid,
        reason => code_of(reason),
    })?;
    for name in names.into_iter().flatten() {
        tell.fact(Found::Changed(name)).await;
    }
    tell.fact(Found::Repaired(repaired)).await;
    Ok(())
}

/// How many of the files that were changed are told by name.
pub(crate) const MOST_CHANGED: usize = 10;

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
