// SPDX-License-Identifier: GPL-3.0-only

//! Reads all of a package, and hands it to the updater.

use oxiflipper_app::Tell;
use oxiflipper_packages::{
    Asker, OnCard, Place, Ports, Word, described, is_too_low, kilobytes, known_speed, leave_word, restart,
};
use oxiflipper_ports::{
    Slot, Stop,
    machine::{Ask, Chip, Start as Restart, Whole},
};
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_ui::{Ending, card_code};
use oxiflipper_update::{Checked, Device, Part, Problem, Reason, Step, Workspace, check, check_files};
use oxiflipper_updating::{Rest, Speed};

use super::until;
use crate::work::{Found, Recovery, Work};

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
    let whole = Whole::new(ports.machine);
    match work {
        Work::Recovery(which) => {
            let start = match which {
                Recovery::Chip => Restart::Recovery,
                Recovery::Ours => Restart::OwnRecovery,
            };
            restart(ports.card, ports.clock, whole.ask(Ask::Restart(start), &mut |_, _| {})).await;
        }
        _ => restart(ports.card, ports.clock, whole.install(permit)).await,
    }
    Ending::Failed(ProblemCode::Failed)
}

async fn begin(
    work: &Work,
    ports: Ports<'_>,
    asker: Asker<'_>,
    space: &mut Workspace,
    tell: &Tell<'_, Found>,
) -> Result<Next, ProblemCode> {
    let count = |done, total| tell.progress(done, total);
    let card = &mut OnCard::new(ports.card, Some(&count));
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
            if is_too_low(ports.battery.charge()) {
                tell.fact(Found::BatteryIsLow).await;
            } else if let Some(Pace { rest, speed }) = look_at(card, place, ports, space, tell).await? {
                let word = Word {
                    date: ports.clock.date(),
                    by_program: asker.program.is_some(),
                    wants: None,
                    reader: *reader,
                    rest,
                    speed: Some(speed),
                };
                if leave_word(card, place, word, ports.own).await.is_err() {
                    tell.fact(Found::Refused(Step::Package.problem(Reason::CardWrite))).await;
                    return Ok(Next::Nothing);
                }
                return Ok(Next::Restart(rest));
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
    let begun = known_speed(card).await.map_err(card_code)?.unwrap_or_default();
    tell.fact(Found::Speed(begun)).await;
    let (package, _) = described(card, place, ports.machine.chip()).await.map_err(card_code)?;
    let load = package.load;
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
