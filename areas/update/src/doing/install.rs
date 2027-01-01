// SPDX-License-Identifier: GPL-3.0-only

//! Reads all of a package, and hands it to the updater.

use oxiflipper_app::Tell;
use oxiflipper_packages::{
    Agreed, Asker, OnCard, Place, Ports, Stayed, Weighed, Yes, described, hand_over, known_speed, restart, weigh,
};
use oxiflipper_ports::{
    Stop, apart,
    machine::{Ask, Start as Restart, Whole},
};
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_ui::{Ending, card_code};
use oxiflipper_update::{Reason, Step, Workspace};
use oxiflipper_updating::{Reader, Rest};

use super::until;
use crate::work::{Found, Recovery, Work};

/// What is left to do once nothing speaks against it, and then nothing stops it any more.
#[allow(clippy::large_enum_variant, reason = "there is one of it, and no heap to put the package in")]
enum Next {
    Nothing,
    HandOver(Weighed, Agreed, Reader),
}

pub async fn install(
    work: &Work,
    ports: Ports<'_>,
    asker: Asker<'_>,
    space: &mut Workspace,
    stop: &Stop,
    tell: &Tell<'_, Found>,
) -> Ending {
    let mut reading = Reading { work, ports, space, tell };
    let next = match apart(|| until(work, asker, stop, || reading.begin())).await {
        Ok(next) => next,
        Err(ending) => return ending,
    };
    let Some(permit) = asker.permit else { return Ending::Done };
    match next {
        Next::Nothing => Ending::Done,
        Next::HandOver(weighed, agreed, reader) => {
            tell.fact(Found::Installing(weighed.rest)).await;
            let yes = Yes { permit, agreed, by_program: asker.program.is_some(), reader };
            let found = match apart(|| hand_over(ports, &weighed, yes)).await {
                Stayed::Against(against) => Found::Against(against),
                Stayed::Card(_) => Found::NotBegun(Step::Package.problem(Reason::CardWrite)),
                Stayed::Machine(_) | Stayed::DidNotStart => return Ending::Failed(ProblemCode::Failed),
            };
            tell.fact(found).await;
            Ending::Done
        }
    }
}

/// Until the device gets power, or it is told to stop.
pub async fn wait_for_cable(ports: Ports<'_>, stop: &Stop) -> Ending {
    let comes = async || {
        while !ports.battery.charge().is_charging {
            ports.clock.sleep(500).await;
        }
    };
    stop.race(comes).await.map_or(Ending::Stopped, |()| Ending::Done)
}

/// Restarts the device without its firmware. It only comes back when that did not begin.
pub async fn recover(which: Recovery, ports: Ports<'_>, asker: Asker<'_>, tell: &Tell<'_, Found>) -> Ending {
    if asker.permit.is_none() {
        return Ending::Failed(ProblemCode::Refused);
    }
    let start = match which {
        Recovery::Chip => Restart::Recovery,
        Recovery::Ours => Restart::OwnRecovery,
    };
    tell.fact(Found::Installing(Rest::default())).await;
    let whole = Whole::new(ports.machine);
    restart(ports.card, ports.clock, whole.ask(Ask::Restart(start), &mut |_, _| {})).await;
    Ending::Failed(ProblemCode::Failed)
}

/// All that a package is read with. It goes along as one thing, because what waits is on the stack once more when it begins
/// with many.
struct Reading<'a> {
    work: &'a Work,
    ports: Ports<'a>,
    space: &'a mut Workspace,
    tell: &'a Tell<'a, Found>,
}

impl Reading<'_> {
    async fn begin(&mut self) -> Result<Next, ProblemCode> {
        match self.work {
            Work::Check { place } => {
                let agreed = Agreed { unsigned: true, other_options: true };
                _ = apart(|| self.look_at(place, agreed)).await?;
            }
            Work::Install { place, agreed, reader } => {
                // Nobody signs a package yet, so all of them need a yes.
                if !agreed.unsigned {
                    return Err(ProblemCode::Refused);
                }
                if let Some(weighed) = apart(|| self.look_at(place, *agreed)).await? {
                    return Ok(Next::HandOver(weighed, *agreed, *reader));
                }
            }
            _ => return Err(ProblemCode::Unsupported),
        }
        Ok(Next::Nothing)
    }

    /// Reads all of a package and writes nothing. It gives it when nothing speaks against it, and tells all that does.
    async fn look_at(&mut self, place: &Place, agreed: Agreed) -> Result<Option<Weighed>, ProblemCode> {
        let Self { ports, space, tell, .. } = self;
        let told = |done, total| tell.progress(done, total);
        let card = &mut OnCard::new(ports.card, Some(&told));
        let speed = known_speed(card).await.map_err(card_code)?.unwrap_or_default();
        tell.fact(Found::Speed(speed)).await;
        // The bar needs to know how much there is before the first of it was read.
        let (package, _) = apart(|| described(card, place, ports.machine.chip())).await.map_err(card_code)?;
        tell.fact(Found::Package(package)).await;
        let weighed = apart(|| weigh(card, *ports, place, space)).await.map_err(card_code)?;
        if weighed.against.problem.is_none() && !weighed.against.has_no_updater {
            tell.fact(Found::Fits { kilobytes: weighed.kilobytes }).await;
        }
        if weighed.against.stops(agreed) {
            tell.fact(Found::Against(weighed.against)).await;
            return Ok(None);
        }
        Ok(Some(weighed))
    }
}
