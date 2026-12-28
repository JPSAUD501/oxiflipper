// SPDX-License-Identifier: GPL-3.0-only

//! What the screens want done, what comes of it, and how it is done with the ports of the device.

use oxiflipper_app::Tell;
use oxiflipper_design::Text;
use oxiflipper_packages::{
    Asker, OnCard, Place, Ports, VERSION, Version, Walk, Word, beside, called, describe, is_file, is_too_low,
    leave_word, put_back_for, restart, version, version_of,
};
use oxiflipper_ports::{
    Slot, Stop,
    machine::{Trouble, Whole},
    parts::{Part, Parts, State},
};
use oxiflipper_protocol::oxi::{Effect, ProblemCode};
use oxiflipper_storage::Error;
use oxiflipper_ui::{Ending, Needs, Stays, card_code};
use oxiflipper_update::{Files as _, Reason};
use oxiflipper_updating::{Reader, Rest};

/// So much of the way is done when the device restarts. The updater goes on from there. Nobody read the package, so nobody
/// knows how long it takes.
pub const ON_THE_WAY: Rest = Rest { bar: 10, left: None };

/// The name of a screen, such as "infrared.learn".
pub type Screen = Text<32>;

#[derive(Clone, PartialEq, Eq, Debug, Stays)]
pub enum Work {
    /// Looks at each part, and for a package that has them.
    Look {
        /// Reads first how the last repair ended.
        is_after: bool,
    },
    /// Looks again, and restarts the device to install the package. Until [`Found::Restarting`] it can be stopped, and
    /// nothing has changed.
    PutBack {
        /// The one that the person said yes to. Without it, the one of this version and no other.
        place: Option<Place>,
        wants: Screen,
        may_be_unsigned: bool,
        reader: Reader,
    },
}

impl oxiflipper_ui::Work for Work {
    fn effect(&self) -> Effect {
        match self {
            Self::Look { .. } => Effect::Reads,
            // What is critical cannot be stopped, and most of this one can. Its screen says when it cannot any more.
            Self::PutBack { .. } => Effect::Replaces,
        }
    }

    fn needs(&self) -> Needs {
        match self {
            Self::Look { .. } | Self::PutBack { .. } => Needs::NOTHING,
        }
    }

    fn name(&self) -> &'static str {
        match self {
            Self::Look { .. } => "parts.list",
            Self::PutBack { .. } => "parts.repair",
        }
    }
}

#[derive(Clone, PartialEq, Eq, Debug, Stays)]
pub enum Found {
    /// How the last repair ended: what it was for, and what went wrong, if anything did.
    After(Screen, Option<Reason>),
    Part(Part),
    /// The best that the card has to put the parts back.
    Offer(Offer),
    BatteryIsLow,
    /// The card needs so many bytes more.
    Lacks(u64),
    /// From here on it goes on by itself, over a restart.
    Restarting,
}

#[derive(Clone, PartialEq, Eq, Debug, Default, Stays)]
pub enum Offer {
    #[default]
    Nothing,
    Package {
        place: Place,
        name: Text<40>,
        /// The version of it, when it is not the one in use.
        other: Option<Version>,
        /// So many bytes its files take on the card.
        needs: u32,
    },
    /// There is one, and it cannot be used.
    Broken(Reason),
}

/// Does a work to its end, or until it is told to stop.
pub async fn work(
    work: &Work,
    ports: Ports<'_>,
    parts: &dyn Parts,
    asker: Asker<'_>,
    stop: &Stop,
    tell: &Tell<'_, Found>,
) -> Ending {
    if asker.permit.is_none() && matches!(work, Work::PutBack { .. }) {
        return Ending::Failed(ProblemCode::Refused);
    }
    let restarts = match stop.race(|| begin(work, ports, parts, asker, tell)).await {
        Err(_) => return Ending::Stopped,
        Ok(Err(code)) => return Ending::Failed(code),
        Ok(Ok(restarts)) => restarts,
    };
    let Some(permit) = asker.permit.filter(|_| restarts) else { return Ending::Done };
    tell.fact(Found::Restarting).await;
    restart(ports.card, ports.clock, Whole::new(ports.machine).install(permit)).await;
    Ending::Failed(ProblemCode::Failed)
}

/// Says whether the updater is to go on from here.
async fn begin(
    work: &Work,
    ports: Ports<'_>,
    parts: &dyn Parts,
    asker: Asker<'_>,
    tell: &Tell<'_, Found>,
) -> Result<bool, ProblemCode> {
    let card = &mut OnCard::new(ports.card, None);
    if let Work::Look { is_after: true } = work
        && let Some((wants, reason)) = put_back_for(card).await.map_err(card_code)?
    {
        tell.fact(Found::After(wants, reason)).await;
    }
    let (mut number, mut is_whole) = (0, true);
    while let Some(part) = parts.look(number).await.map_err(code)? {
        is_whole &= part.state == State::Here;
        tell.fact(Found::Part(part)).await;
        number += 1;
    }
    if is_whole {
        return Ok(false);
    }
    let offer = choose(card, ports).await.map_err(card_code)?;
    tell.fact(Found::Offer(offer.clone())).await;
    let Work::PutBack { place: chosen, wants, may_be_unsigned, reader } = work else { return Ok(false) };
    let (place, needs) = match offer {
        Offer::Package { place, other, needs, .. }
            if chosen.as_ref().map_or(other.is_none(), |chosen| *chosen == place) =>
        {
            (place, needs)
        }
        Offer::Broken(_) => return Ok(false),
        _ => return Err(ProblemCode::NotFound),
    };
    // Nobody signs a package yet, so all of them need a yes.
    if !may_be_unsigned {
        return Err(ProblemCode::Refused);
    }
    if is_too_low(ports.battery.charge()) {
        tell.fact(Found::BatteryIsLow).await;
        return Ok(false);
    }
    let free = Slot::new(ports.card).space().await.map_err(card_code)?.free;
    if u64::from(needs) > free {
        tell.fact(Found::Lacks(u64::from(needs) - free)).await;
        return Err(ProblemCode::Full);
    }
    let wants = if wants.as_str().is_empty() { "parts" } else { wants.as_str() };
    let word = Word {
        date: ports.clock.date(),
        by_program: asker.program.is_some(),
        wants: Some(wants),
        reader: *reader,
        rest: ON_THE_WAY,
        speed: None,
    };
    leave_word(card, &place, word, ports.own).await.map_err(card_code)?;
    Ok(true)
}

const fn code(trouble: Trouble) -> ProblemCode {
    match trouble {
        Trouble::NoCard | Trouble::OtherCard => ProblemCode::NoCard,
        Trouble::InUse => ProblemCode::Busy,
        Trouble::Full => ProblemCode::Full,
        Trouble::Locked => ProblemCode::CardLocked,
        Trouble::Failed => ProblemCode::CardUnreadable,
    }
}

/// The package of this version. If there is none that is whole, what is wrong with it, or the newest of another version,
/// or what is wrong with one that nobody can read, in this order. It does not read all of the package: the updater does
/// that before it changes anything.
async fn choose(card: &mut OnCard<'_, '_>, ports: Ports<'_>) -> Result<Offer, Error> {
    let (chip, here) = (ports.machine.chip(), version(VERSION));
    let (mut best, mut offer) = ((0, None), Offer::Nothing);
    let mut walk = Walk::START;
    while let Some(place) = walk.next(card).await? {
        let Some(place) = place else { continue };
        let (rank, found) = match describe(card, &place, &chip.options).await? {
            Err(reason) => ((1, None), Offer::Broken(reason)),
            Ok((description, _)) => {
                let name = called(&description.info);
                let version = version_of(name.as_str());
                if version.is_none() || (chip.target != 0 && description.target != chip.target) {
                    continue;
                }
                let is_other = version != here;
                let files = [&description.loader, &description.firmware, &description.resources];
                let mut is_whole = files.iter().all(|file| !file.is_empty());
                for file in files {
                    is_whole = is_whole && is_file(card, beside(&place, file).as_str()).await?;
                }
                match (is_whole, is_other) {
                    (true, _) => {
                        let needs = size(card, beside(&place, &description.resources).as_str()).await?;
                        let other = version.filter(|_| is_other);
                        (
                            (if is_other { 2 } else { 4 }, version),
                            Offer::Package { place: place.clone(), name, other, needs },
                        )
                    }
                    (false, false) => ((3, None), Offer::Broken(Reason::NotWhole)),
                    (false, true) => continue,
                }
            }
        };
        if rank > best {
            (best, offer) = (rank, found);
        }
    }
    Ok(offer)
}

/// How large an archive is when it is unpacked: with gzip, its last four bytes say it.
async fn size(card: &mut OnCard<'_, '_>, archive: &str) -> Result<u32, Error> {
    let (mut file, mut last) = (card.open(archive).await?, [0; 4]);
    let size = file.size();
    if !archive.ends_with("gz") {
        return Ok(u32::try_from(size).unwrap_or(u32::MAX));
    }
    card.read(&mut file, size.saturating_sub(4), &mut last).await?;
    Ok(u32::from_le_bytes(last))
}
