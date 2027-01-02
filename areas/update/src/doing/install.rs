// SPDX-License-Identifier: GPL-3.0-only

//! Reads all of a package, and hands it to the updater.

use oxiflipper_packages::{
    Agreed, OnCard, Place, Stayed, Weighed, Yes, described, forget, hand_over, known_speed, restart, weigh,
};
use oxiflipper_ports::{
    Stop,
    machine::{Ask, Start as Restart, Whole},
};
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_ui::Ending;
use oxiflipper_update::{Reason, Step, Workspace};
use oxiflipper_updating::Rest;

use super::{Doing, Until, missed};
use crate::work::{Found, Recovery, Work};

pub fn install(work: &Work, doing: Doing<'_>, space: &mut Workspace) -> Ending {
    let (place, agreed) = match work {
        Work::Check { place } => (place, Agreed { unsigned: true, other_options: true }),
        Work::Install { place, agreed, .. } => (place, *agreed),
        _ => return Ending::Failed(ProblemCode::Unsupported),
    };
    let weighed = doing.is_allowed(work).and_then(|()| {
        // Nobody signs a package yet, so all of them need a yes.
        if !agreed.unsigned { Err(Ending::Failed(ProblemCode::Refused)) } else { look_at(place, agreed, &doing, space) }
    });
    let weighed = match weighed {
        Ok(Some(weighed)) => weighed,
        Ok(None) => return Ending::Done,
        Err(ending) => return doing.ended(Err(ending)),
    };
    let (Work::Install { reader, .. }, Some(permit)) = (work, doing.asker.permit) else { return Ending::Done };
    // Nothing stops it from here on.
    let never = Stop::new();
    let doing = Doing { here: doing.here.with(&never), ..doing };
    let yes = Yes { permit, agreed, by_program: doing.asker.program.is_some(), reader: *reader };
    let done = doing.says(Found::Installing(weighed.rest)).and_then(|()| {
        doing.says(match hand_over(doing.here, doing.ports, &weighed, yes) {
            Stayed::Against(against) => Found::Against(against),
            Stayed::Card(_) => Found::NotBegun(Step::Package.problem(Reason::CardWrite)),
            Stayed::Machine(_) | Stayed::DidNotStart => return Err(Ending::Failed(ProblemCode::Failed)),
        })
    });
    doing.ended(done)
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
fn look_at(place: &Place, agreed: Agreed, doing: &Doing<'_>, space: &mut Workspace) -> Until<Option<Weighed>> {
    let (files, tell) = (doing.files(), doing.tell);
    doing.says(Found::Speed(known_speed(files).map_err(missed)?.unwrap_or_default()))?;
    // The bar needs to know how much there is before the first of it was read.
    let (package, _) = described(files, place, doing.ports.machine.chip()).map_err(missed)?;
    doing.says(Found::Package(package))?;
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
