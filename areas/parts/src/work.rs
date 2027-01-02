// SPDX-License-Identifier: GPL-3.0-only

//! What the screens want done, what comes of it, and how it is done with the ports of the device.

use oxiflipper_app::Tell;
use oxiflipper_design::Text;
use oxiflipper_packages::{
    Place, Ports, VERSION, Version, Walk, beside, called, describe, put_back, size, version, version_of,
};
use oxiflipper_ports::{
    Missed, PlainFiles, Stand, Stopped,
    machine::Trouble,
    parts::{Part, Parts, State},
};
use oxiflipper_protocol::oxi::{Effect, ProblemCode};
use oxiflipper_storage::Error;
use oxiflipper_ui::{Ending, Needs, Stays, card_code};
use oxiflipper_update::Reason;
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
    /// As much of that as the part that is always there can do: up to the first one that is not here, and for no other
    /// package than that of this version.
    Seek { is_after: bool },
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
            Self::Look { .. } | Self::Seek { .. } => Effect::Reads,
            // What is critical cannot be stopped, and most of this one can. Its screen says when it cannot any more.
            Self::PutBack { .. } => Effect::Replaces,
        }
    }

    fn needs(&self) -> Needs {
        Needs::NOTHING
    }

    fn name(&self) -> &'static str {
        match self {
            Self::Look { .. } | Self::Seek { .. } => "parts.list",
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

impl Offer {
    pub(crate) const fn place(&self) -> Option<&Place> {
        if let Self::Package { place, .. } = self { Some(place) } else { None }
    }
}

/// Looks at all of it, until it is told to stop.
pub fn work(work: &Work, ports: Ports<'_>, parts: &dyn Parts, here: Stand<'_>, tell: &Tell<'_, Found>) -> Ending {
    let Work::Look { is_after } = work else { return Ending::Failed(ProblemCode::Unsupported) };
    match look(*is_after, ports, parts, here, tell) {
        Ok(()) => Ending::Done,
        Err(ending) => ending,
    }
}

fn look(
    is_after: bool,
    ports: Ports<'_>,
    parts: &dyn Parts,
    here: Stand<'_>,
    tell: &Tell<'_, Found>,
) -> Result<(), Ending> {
    let files = PlainFiles::new(ports.card, here);
    let says = |found| here.wait(tell.fact(found)).map_err(|Stopped| Ending::Stopped);
    if is_after && let Some((wants, reason)) = put_back(files).map_err(missed)? {
        says(Found::After(wants, reason))?;
    }
    let (mut number, mut is_whole) = (0, true);
    while let Some(part) = here.wait(parts.look(number)).map_err(|Stopped| Ending::Stopped)?.map_err(code)? {
        is_whole &= part.state == State::Here;
        says(Found::Part(part))?;
        number += 1;
    }
    if !is_whole {
        says(Found::Offer(choose(files, ports).map_err(missed)?))?;
    }
    Ok(())
}

pub(crate) const fn missed(missed: Missed) -> Ending {
    match missed {
        Missed::Stopped => Ending::Stopped,
        Missed::Card(error) => Ending::Failed(card_code(error)),
    }
}

pub(crate) const fn code(trouble: Trouble) -> Ending {
    Ending::Failed(match trouble {
        Trouble::NoCard | Trouble::OtherCard => ProblemCode::NoCard,
        Trouble::InUse => ProblemCode::Busy,
        Trouble::Full => ProblemCode::Full,
        Trouble::Locked => ProblemCode::CardLocked,
        Trouble::Failed => ProblemCode::CardUnreadable,
    })
}

/// The package of this version. If there is none that is whole, what is wrong with it, or the newest of another version,
/// or what is wrong with one that nobody can read, in this order. It does not read all of the package: the updater does
/// that before it changes anything.
fn choose(files: PlainFiles<'_>, ports: Ports<'_>) -> Result<Offer, Missed> {
    let (chip, here) = (ports.machine.chip(), version(VERSION));
    let (mut best, mut offer) = ((0, None), Offer::Nothing);
    let mut walk = Walk::START;
    while let Some(place) = walk.next(files)? {
        let Some(place) = Place::whole(place.as_str()) else { continue };
        let (rank, found) = match describe(files, &place, &chip.options) {
            // Most folders have none.
            Err(Missed::Card(Error::NotFound | Error::NotAFolder | Error::IsAFolder)) => continue,
            Err(missed) => return Err(missed),
            Ok(Err(reason)) => ((1, None), Offer::Broken(reason)),
            Ok(Ok((description, _))) => {
                let name = called(&description.info);
                let version = version_of(name.as_str());
                if version.is_none() || (chip.target != 0 && description.target != chip.target) {
                    continue;
                }
                let is_other = version != here;
                let mut needs = Some(0);
                for file in [&description.loader, &description.firmware, &description.resources] {
                    needs = size(files, beside(&place, file).as_str())?.filter(|_| needs.is_some());
                }
                match (needs, is_other) {
                    (Some(needs), _) => (
                        (if is_other { 2 } else { 4 }, version),
                        Offer::Package { place, name, other: version.filter(|_| is_other), needs },
                    ),
                    (None, false) => ((3, None), Offer::Broken(Reason::NotWhole)),
                    (None, true) => continue,
                }
            }
        };
        if rank > best {
            (best, offer) = (rank, found);
        }
    }
    Ok(offer)
}
