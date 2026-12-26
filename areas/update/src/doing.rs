// SPDX-License-Identifier: GPL-3.0-only

//! Does what the screens want done, with the ports of the device.

use core::ops::ControlFlow;

use oxiflipper_app::Tell;
use oxiflipper_design::Text;
use oxiflipper_files::Place as Start;
use oxiflipper_packages::{
    NEWS, OnCard, Place, VERSION, Walk, Word, beside, described, is_file, is_too_low, kilobytes, last, leave_word,
    restart, version,
};
use oxiflipper_ports::{
    Battery, Card, Clock, Folder, Permit, Slot, Stop,
    machine::{Ask, Chip, Machine, Start as Restart, Whole},
};
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_storage::{Error, Info, Place as InFolder};
use oxiflipper_ui::{Ending, Language, card_code};
use oxiflipper_update::{
    Device, Files as _, LAST, Part, Reason, Step, Workspace, check, repair_files, restore_settings, save_settings,
};

use crate::work::{Found, Work};

/// Where the copies of the settings are.
const BACKUPS: Folder = Folder::new("backup");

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
    let start = async {
        let whole = Whole::new(ports.machine);
        match work {
            Work::Bootloader => whole.ask(Ask::Restart(Restart::Recovery), &mut |_, _| {}).await,
            _ => whole.install(permit).await,
        }
    };
    restart(ports.card, ports.clock, start).await;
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
    let progress = |done, total| tell.progress(done, total);
    let card = &mut OnCard::new(ports.card, Some(&progress));
    match work {
        Work::Look => look(card, ports, tell).await?,
        Work::WaitForCable => {
            while !ports.battery.charge().is_charging {
                ports.clock.sleep(500).await;
            }
        }
        Work::Describe { place } => {
            let (package, _) = described(card, place, ports.machine.chip()).await.map_err(card_code)?;
            tell.fact(Found::Package(package)).await;
        }
        Work::Check { place } => _ = look_at(card, place, ports, space, tell).await?,
        Work::Install { place, may_be_unsigned } => {
            // Nobody signs a package yet, so all of them need a yes.
            if !may_be_unsigned {
                return Err(ProblemCode::Refused);
            }
            if is_too_low(ports.battery.charge()) {
                tell.fact(Found::BatteryIsLow).await;
            } else if look_at(card, place, ports, space, tell).await? {
                let word = Word { date: ports.clock.date(), by_program: asker.is_program, wants: None };
                if let Err(reason) = leave_word(card, place, word).await {
                    tell.fact(Found::Refused(Step::Package.problem(reason))).await;
                    return Ok(Next::Nothing);
                }
                return Ok(Next::Restart);
            }
        }
        Work::News { place, language } => news(card, place, *language, tell).await?,
        Work::Last => {
            if let Some(last) = last(card).await.map_err(card_code)? {
                tell.fact(Found::Last(last)).await;
            }
        }
        Work::Backups => backups(card, tell).await?,
        Work::Save { to } => {
            let (place, bytes) = save(card, to.as_ref(), ports, space).await?;
            tell.fact(Found::Saved { place, bytes }).await;
        }
        Work::Restore { from } => {
            card.stat(from.as_str()).await.map_err(card_code)?;
            let (place, bytes) = save(card, None, ports, space).await?;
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

async fn look(card: &mut OnCard<'_, '_>, ports: Ports<'_>, tell: &Tell<'_, Found>) -> Result<(), ProblemCode> {
    if is_file(card, LAST).await.map_err(card_code)? {
        tell.fact(Found::HasLast).await;
    }
    let mut walk = Walk::START;
    while let Some(place) = walk.next(card).await.map_err(card_code)? {
        let found = match place {
            Some(place) => Found::Package(described(card, &place, ports.machine.chip()).await.map_err(card_code)?.0),
            None => Found::Unnamed,
        };
        tell.fact(found).await;
    }
    Ok(())
}

/// Reads all of a package, and tells whether it can be installed.
async fn look_at(
    card: &mut OnCard<'_, '_>,
    place: &Place,
    ports: Ports<'_>,
    space: &mut Workspace,
    tell: &Tell<'_, Found>,
) -> Result<bool, ProblemCode> {
    let (package, description) = described(card, place, ports.machine.chip()).await.map_err(card_code)?;
    tell.fact(Found::Package(package)).await;
    if let Some(description) = description {
        let mut total = 0;
        for name in [&description.loader, &description.firmware, &description.radio.file, &description.resources] {
            let path = beside(place, name);
            total += card.stat(path.as_str()).await.map_or(0, |info| info.size);
        }
        card.count_to(total);
    }
    let Chip { target, end, options, radio } = ports.machine.chip();
    let device = Device { target, end, options, radio };
    let problem = match check(card, place.as_str(), &device, space).await {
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
async fn save(
    card: &mut OnCard<'_, '_>,
    to: Option<&Place>,
    ports: Ports<'_>,
    space: &mut Workspace,
) -> Result<(Place, u32), ProblemCode> {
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
    let bytes = save_settings(card, place.as_str(), is_private, space).await.map_err(code_of)?;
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
        let (package, description) = described(card, &place, ports.machine.chip()).await.map_err(card_code)?;
        if package.wrong.is_none()
            && package.version().is_some()
            && package.version() == version(VERSION)
            && let Some(description) = description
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
    let repaired = repair_files(card, archive.as_str(), replaces, space, &mut changed).await;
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
