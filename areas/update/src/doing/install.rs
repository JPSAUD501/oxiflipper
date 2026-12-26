// SPDX-License-Identifier: GPL-3.0-only

//! Reads all of a package, and hands it to the updater.

use oxiflipper_app::Tell;
use oxiflipper_design::Text;
use oxiflipper_ports::{
    Slot, Stop,
    machine::{Ask, Chip, Start as Restart, Whole},
};
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_rescue::POINTER;
use oxiflipper_storage::Error;
use oxiflipper_ui::{Ending, card_code};
use oxiflipper_update::{Checked, Device, Files as _, Part, Problem, Reason, Step, Workspace, check, check_files};
use oxiflipper_updating::{ASKED, Load, Reader, Rest, Speed};

use super::{Asker, OnCard, Ports, described, kilobytes, known_speed, path, until};
use crate::{
    VERSION,
    packages::Place,
    work::{Found, Recovery, Work},
};

/// With less than this many percent and no cable the power could end in the middle.
const ENOUGH: u8 = 30;
/// Long enough for the last picture to get to the display, which keeps it over the restart.
const LAST_PICTURE: u64 = 500;
/// A device that is still here after this did not start again.
const RESTART: u64 = 5_000;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Next {
    Nothing,
    /// The updater goes on from there.
    Restart(Rest),
}

pub async fn install(
    work: &Work,
    ports: Ports<'_>,
    asker: Asker<'_>,
    space: &mut Workspace,
    stop: &Stop,
    tell: &Tell<'_, Found>,
) -> Ending {
    let next = match until(work, asker, stop, || begin(work, ports, asker, space, tell)).await {
        Ok(next) => next,
        Err(ending) => return ending,
    };
    let (Some(permit), Next::Restart(rest)) = (asker.permit, next) else { return Ending::Done };
    tell.fact(Found::Installing(rest)).await;
    ports.clock.sleep(LAST_PICTURE).await;
    // It is gone before there is an answer, or a little after it.
    let whole = Whole::new(ports.machine);
    let _ = match work {
        Work::Recovery(which) => {
            let start = match which {
                Recovery::Chip => Restart::Recovery,
                Recovery::Ours => Restart::OwnRecovery,
            };
            whole.ask(Ask::Restart(start), &mut |_, _| {}).await
        }
        _ => whole.install(permit).await,
    };
    ports.clock.sleep(RESTART).await;
    // Nothing began, so nobody finds an update that waits.
    let _ = OnCard::new(ports.card, None).delete(POINTER).await;
    Ending::Failed(ProblemCode::Failed)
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
        Work::WaitForCable => {
            while !ports.battery.charge().is_charging {
                ports.clock.sleep(500).await;
            }
        }
        Work::Check { place } => _ = look_at(card, place, ports, space, tell).await?,
        Work::Install { place, may_be_unsigned, reader } => {
            // Nobody signs a package yet, so all of them need a yes.
            if !may_be_unsigned {
                return Err(ProblemCode::Refused);
            }
            let charge = ports.battery.charge();
            if !charge.is_charging && charge.percent.is_some_and(|percent| percent < ENOUGH) {
                tell.fact(Found::BatteryIsLow).await;
            } else if let Some(pace) = look_at(card, place, ports, space, tell).await? {
                if let Err(reason) = leave_word(card, place, *reader, &pace, ports, asker).await {
                    tell.fact(Found::Refused(Step::Package.problem(reason))).await;
                    return Ok(Next::Nothing);
                }
                return Ok(Next::Restart(pace.rest));
            }
        }
        Work::Recovery(_) => return Ok(Next::Restart(Rest::default())),
        _ => return Err(ProblemCode::Unsupported),
    }
    Ok(Next::Nothing)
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

/// What the check of a package told about this card.
struct Pace {
    rest: Rest,
    speed: Speed,
}

/// Reads all of a package, and tells whether it can be installed. It gives nothing when it cannot.
async fn look_at(
    card: &mut OnCard<'_, '_>,
    place: &Place,
    ports: Ports<'_>,
    space: &mut Workspace,
    tell: &Tell<'_, Found>,
) -> Result<Option<Pace>, ProblemCode> {
    let begun = known_speed(card).await?.unwrap_or_default();
    tell.fact(Found::Speed(begun)).await;
    let (package, _) = described(card, place, ports).await.map_err(card_code)?;
    let load: Load = package.load;
    tell.fact(Found::Package(package)).await;
    card.count_to(u64::from(load.all()) * 1024);
    let start = ports.clock.now();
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
                    tell.fact(Found::Fits { kilobytes: kilobytes(checked.room) }).await;
                    let took = u32::try_from(ports.clock.now() - start).unwrap_or(u32::MAX);
                    let speed = Speed::of(load.all(), took).unwrap_or(begun);
                    return Ok(Some(Pace { rest: load.at(load.all(), begun, speed), speed }));
                }
            }
        }
    };
    tell.fact(Found::Refused(problem)).await;
    Ok(None)
}

/// Writes down which package it is, how the person reads and where the bar is, for the updater. For the screens after it
/// there is who asked for it, and for the next update how fast this card is.
async fn leave_word(
    card: &mut OnCard<'_, '_>,
    place: &Place,
    reader: Reader,
    pace: &Pace,
    ports: Ports<'_>,
    asker: Asker<'_>,
) -> Result<(), Reason> {
    let failed = |_: Error| Reason::CardWrite;
    let now = ports.clock.date();
    let folder = place.as_str().rsplit_once('/').map_or("", |(folder, _)| folder);
    let asked = Text::<384>::from_format(format_args!(
        "Filetype: Oxiflipper asked for an update\nVersion: 1\nFolder: {folder}\nFrom: {VERSION}\n\
         Date: {:04}-{:02}-{:02} {:02}:{:02}\nBy: {}\n{}{}Speed: {}\n",
        now.year,
        now.month,
        now.day,
        now.hour,
        now.minute,
        if asker.is_program { "program" } else { "person" },
        reader.lines().as_str(),
        pace.rest.lines().as_str(),
        pace.speed.0
    ));
    // An update that nobody can say more about is still an update.
    if let Ok(mut saving) = card.files.save(path(ASKED).map_err(failed)?).await
        && saving.write(asked.as_str().as_bytes()).await.is_ok()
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
