// SPDX-License-Identifier: GPL-3.0-only

//! Reads all of a package, and hands it to the updater.

use oxiflipper_packages::{
    Agreed, OnCard, Place, Stayed, Weighed, Yes, forget, hand_over, known_speed, restart, weigh,
};
use oxiflipper_ports::{
    Stop,
    machine::{Ask, Start as Restart, Whole},
};
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_ui::Ending;
use oxiflipper_update::{Reason, Step, Workspace};
use oxiflipper_updating::Rest;

use super::{Doing, Until, look::describe, missed};
use crate::work::{Found, Recovery, Work};

pub fn install(work: &Work, doing: Doing<'_>, space: &mut Workspace) -> Ending {
    let (place, agreed) = match work {
        Work::Check { place } => (place, Agreed { unsigned: true, other_options: true }),
        Work::Install { place, agreed, .. } => (place, *agreed),
        _ => return Ending::Failed(ProblemCode::Unsupported),
    };
    // Nobody signs a package yet, so all of them need a yes.
    let is_refused = if agreed.unsigned { Ok(()) } else { Err(Ending::Failed(ProblemCode::Refused)) };
    if let Err(ending) = doing.is_allowed(work).and(is_refused) {
        return doing.ended(Err(ending));
    }
    let weighed = read(place, agreed, &doing, space);
    let weighed = match &weighed {
        Ok(Some(weighed)) => weighed,
        Ok(None) => return Ending::Done,
        Err(ending) => return doing.ended(Err(*ending)),
    };
    match (work, doing.asker.permit) {
        (Work::Install { reader, .. }, Some(permit)) => {
            let by_program = doing.asker.program.is_some();
            // Nothing stops it from here on.
            let never = Stop::new();
            let doing = Doing { here: doing.here.with(&never), ..doing };
            doing.ended(begin(weighed, Yes { permit, agreed, by_program, reader: *reader }, &doing))
        }
        _ => Ending::Done,
    }
}

#[inline(never)]
fn begin(weighed: &Weighed, yes: Yes<'_>, doing: &Doing<'_>) -> Until<()> {
    doing.says(Found::Installing(weighed.rest))?;
    doing.says(match hand_over(doing.here, doing.ports, weighed, yes) {
        Stayed::Against(against) => Found::Against(against),
        Stayed::Card(_) => Found::NotBegun(Step::Package.problem(Reason::CardWrite)),
        Stayed::Machine(_) | Stayed::DidNotStart => return Err(Ending::Failed(ProblemCode::Failed)),
    })
}

/// Until the device gets power, or it is told to stop.
pub fn wait_for_cable(doing: Doing<'_>) -> Ending {
    while !doing.ports.battery.charge().is_charging {
        if doing.here.wait(doing.ports.clock.sleep(500)).is_err() {
            return Ending::Stopped;
        }
    }
    Ending::Done
}

/// Restarts the device without its firmware. It only comes back when that did not begin.
pub fn recover(which: Recovery, doing: Doing<'_>) -> Ending {
    if doing.asker.permit.is_none() {
        return Ending::Failed(ProblemCode::Refused);
    }
    let start = match which {
        Recovery::Chip => Restart::Recovery,
        Recovery::Ours => Restart::OwnRecovery,
    };
    let never = Stop::new();
    let doing = Doing { here: doing.here.with(&never), ..doing };
    _ = doing.says(Found::Installing(Rest::default()));
    let whole = Whole::new(doing.ports.machine);
    _ = doing.here.wait(restart(doing.ports.clock, whole.ask(Ask::Restart(start), &mut |_, _| {})));
    _ = forget(doing.files());
    Ending::Failed(ProblemCode::Failed)
}

/// Reads all of a package and writes nothing. It gives it when nothing speaks against it, and tells all that does.
#[inline(never)]
fn read(place: &Place, agreed: Agreed, doing: &Doing<'_>, space: &mut Workspace) -> Until<Option<Weighed>> {
    let (files, tell) = (doing.files(), doing.tell);
    doing.says(Found::Speed(known_speed(files).map_err(missed)?.unwrap_or_default()))?;
    // The bar needs to know how much there is before the first of it was read.
    describe(place, doing)?;
    let told = |done, total| tell.progress(done, total);
    let weighed = weigh(&mut OnCard::new(files, Some(&told)), doing.ports, place, space).map_err(missed)?;
    if weighed.against.problem.is_none() && !weighed.against.has_no_updater {
        doing.says(Found::Fits { kilobytes: weighed.kilobytes })?;
    }
    if weighed.against.stops(agreed) {
        doing.says(Found::Against(weighed.against))?;
        return Ok(None);
    }
    Ok(Some(weighed))
}
