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
use oxiflipper_update::{
    ASKED, Checked, Device, Files as _, Part, Problem, Reason, Step, Viewer, Workspace, check, check_files,
};

use super::{Asker, OnCard, Ports, beside, described, kilobytes, path, until};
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
    Restart,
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
    let (Some(permit), Next::Restart) = (asker.permit, next) else { return Ending::Done };
    tell.fact(Found::Installing).await;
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
        Work::Install { place, may_be_unsigned, viewer } => {
            // Nobody signs a package yet, so all of them need a yes.
            if !may_be_unsigned {
                return Err(ProblemCode::Refused);
            }
            let charge = ports.battery.charge();
            if !charge.is_charging && charge.percent.is_some_and(|percent| percent < ENOUGH) {
                tell.fact(Found::BatteryIsLow).await;
            } else if look_at(card, place, ports, space, tell).await? {
                if let Err(reason) = leave_word(card, place, ports, asker, *viewer).await {
                    tell.fact(Found::Refused(Step::Package.problem(reason))).await;
                    return Ok(Next::Nothing);
                }
                return Ok(Next::Restart);
            }
        }
        Work::Recovery(_) => return Ok(Next::Restart),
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

/// Reads all of a package, and tells whether it can be installed.
async fn look_at(
    card: &mut OnCard<'_, '_>,
    place: &Place,
    ports: Ports<'_>,
    space: &mut Workspace,
    tell: &Tell<'_, Found>,
) -> Result<bool, ProblemCode> {
    let (package, description) = described(card, place, ports).await.map_err(card_code)?;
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

/// Writes down which package it is, for the updater, and who asked for it, for the screens after it.
async fn leave_word(
    card: &mut OnCard<'_, '_>,
    place: &Place,
    ports: Ports<'_>,
    asker: Asker<'_>,
    viewer: Viewer,
) -> Result<(), Reason> {
    let failed = |_: Error| Reason::CardWrite;
    let now = ports.clock.date();
    let folder = place.as_str().rsplit_once('/').map_or("", |(folder, _)| folder);
    let [language, held] = viewer.lines();
    let asked = Text::<320>::from_format(format_args!(
        "Filetype: Oxiflipper asked for an update\nVersion: 1\nFolder: {folder}\nFrom: {VERSION}\n\
         Date: {:04}-{:02}-{:02} {:02}:{:02}\nBy: {}\n{language}\n{held}\n",
        now.year,
        now.month,
        now.day,
        now.hour,
        now.minute,
        if asker.is_program { "program" } else { "person" }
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
