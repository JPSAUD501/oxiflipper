// SPDX-License-Identifier: GPL-3.0-only

//! How the part that is always there finds a package, and hands it to the updater.

use oxiflipper_app::Tell;
use oxiflipper_packages::{
    Asker, Place, Ports, Said, VERSION, Word, find, forget, is_too_low, leave, put_back, restart, said, version,
};
use oxiflipper_ports::{
    Errands, Missed, PlainFiles, Stop,
    machine::Whole,
    parts::{Parts, State},
};
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_ui::Ending;
use oxiflipper_update::Reason;

use crate::work::{Found, ON_THE_WAY, Offer, Work, code, missed};

/// Does such a work to its end, or until it is told to stop.
pub async fn mend(
    work: &Work,
    ports: Ports<'_>,
    parts: &dyn Parts,
    asker: Asker<'_>,
    errands: &impl Errands,
    stop: &Stop,
    tell: &Tell<'_, Found>,
) -> Ending {
    let permit = match (work, asker.permit) {
        (Work::PutBack { .. }, None) => return Ending::Failed(ProblemCode::Refused),
        (_, permit) => permit,
    };
    if let Work::Seek { is_after: true } = work {
        match errands.run(stop, |here| put_back(PlainFiles::new(ports.card, here))).await {
            Ok(after) => {
                if let Some((wants, reason)) = after {
                    tell.fact(Found::After(wants, reason)).await;
                }
            }
            Err(why) => return missed(why),
        }
    }
    // The first one that is not there says enough, and each of them is read whole.
    let mut number = 0;
    let lacks = loop {
        match stop.race(|| parts.look(number)).await {
            Err(_) => return Ending::Stopped,
            Ok(Err(trouble)) => return code(trouble),
            Ok(Ok(None)) => return Ending::Done,
            Ok(Ok(Some(part))) if part.state != State::Here => break part,
            Ok(Ok(Some(_))) => number += 1,
        }
    };
    tell.fact(Found::Part(lacks)).await;
    let found = match errands.run(stop, |here| begin(work, ports, asker, PlainFiles::new(ports.card, here))).await {
        Ok(found) => found,
        Err(why) => return missed(why),
    };
    tell.fact(Found::Offer(found.offer)).await;
    let Some(permit) = permit.filter(|_| matches!(work, Work::PutBack { .. })) else { return Ending::Done };
    match found.next {
        Next::Nothing => Ending::Done,
        Next::Fails(code) => Ending::Failed(code),
        Next::Charges => {
            tell.fact(Found::BatteryIsLow).await;
            Ending::Done
        }
        Next::MakesRoom(bytes) => {
            tell.fact(Found::Lacks(bytes)).await;
            Ending::Failed(ProblemCode::Full)
        }
        Next::Restarts => {
            tell.fact(Found::Restarting).await;
            // It is still here after this only when it did not restart, and then nobody waits for an update any more.
            _ = restart(ports.clock, Whole::new(ports.machine).install(permit)).await;
            _ = errands.run(&Stop::new(), |here| forget(PlainFiles::new(ports.card, here))).await;
            Ending::Failed(ProblemCode::Failed)
        }
    }
}

struct Begun {
    offer: Offer,
    next: Next,
}

/// What comes after this, when something is to be put back.
enum Next {
    Nothing,
    Fails(ProblemCode),
    /// The battery.
    Charges,
    /// The person, of so many bytes.
    MakesRoom(u64),
    Restarts,
}

/// Looks for a package, and leaves word of it when that is what is wanted and nothing speaks against it.
fn begin(work: &Work, ports: Ports<'_>, asker: Asker<'_>, files: PlainFiles<'_>) -> Result<Begun, Missed> {
    let here = version(VERSION);
    let found = match work {
        Work::PutBack { place: Some(place), .. } => said(files, place, None)?.map(|said| (place.clone(), said)),
        _ => find(files, here)?,
    };
    let Some((place, Said { name, version, needs })) = found else {
        return Ok(Begun { offer: Offer::Nothing, next: Next::Fails(ProblemCode::NotFound) });
    };
    let Some(needs) = needs else { return Ok(Begun { offer: Offer::Broken(Reason::NotWhole), next: Next::Nothing }) };
    let next = next(work, ports, asker, files, &place, needs)?;
    Ok(Begun { offer: Offer::Package { place, name, other: version.filter(|_| version != here), needs }, next })
}

fn next(
    work: &Work,
    ports: Ports<'_>,
    asker: Asker<'_>,
    files: PlainFiles<'_>,
    place: &Place,
    needs: u32,
) -> Result<Next, Missed> {
    let Work::PutBack { wants, may_be_unsigned, reader, .. } = work else { return Ok(Next::Nothing) };
    // Nobody signs a package yet, so all of them need a yes.
    if !may_be_unsigned {
        return Ok(Next::Fails(ProblemCode::Refused));
    }
    if is_too_low(ports.battery.charge()) {
        return Ok(Next::Charges);
    }
    let free = files.space()?.free;
    if u64::from(needs) > free {
        return Ok(Next::MakesRoom(u64::from(needs) - free));
    }
    let word = Word {
        date: ports.clock.date(),
        by_program: asker.program.is_some(),
        wants: Some(if wants.as_str().is_empty() { "parts" } else { wants.as_str() }),
        reader: *reader,
        rest: ON_THE_WAY,
        speed: None,
    };
    leave(files, place, word, ports.own)?;
    Ok(Next::Restarts)
}
