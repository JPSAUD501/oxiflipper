// SPDX-License-Identifier: GPL-3.0-only

//! The beacon as the shell and the programs have it. The device does all of this by itself, with no screen, without a card
//! and without the part of this area: see [`Finding`].

use oxiflipper_design::Text;
use oxiflipper_findmy::{Battery, Network, Seconds, Strength, Tag};
use oxiflipper_ports::{
    LastingYes, Silent,
    finding::{Finding, How},
};
use oxiflipper_protocol::oxi::{
    FindNetwork, FindState, FindStateBattery, FindStateOwner, FindStateSilence, ProblemCode, Reply, Request,
};
use oxiflipper_ui::{App, Beside, By, Permit, Shell, options::Number};

use crate::{Options, Owner};

/// Whether it can be on for whoever this is. `who` is the name of the program. One that is on goes on, whatever keeps it
/// silent, because that may only be for a while.
pub fn can_begin(finding: &dyn Finding, by: By, who: &str) -> Result<(), ProblemCode> {
    let finds = finding.finds();
    match finds.owner {
        Some(Owner::Agent(other)) if by == By::Agent && other.as_str() != who => Err(ProblemCode::Busy),
        Some(_) => Ok(()),
        None if finds.tag.is_none() => Err(ProblemCode::Invalid),
        None => match finding.silent() {
            Some(Silent::NoStack | Silent::CannotDoIt) => Err(ProblemCode::Failed),
            Some(Silent::InUse) | None => Ok(()),
        },
    }
}

/// Does [`Work::Beacon`](crate::Work::Beacon), also when the shell has another one in its place. It is over with
/// [`Finding::end`], which whoever has the shell calls once that does not want it any more, with what
/// [`Shell::goes_on`] says.
pub fn begin(
    finding: &dyn Finding,
    every: Number<1, 10>,
    strength: Number<0, 6>,
    permit: &Permit,
    who: &str,
) -> Result<(), ProblemCode> {
    finding.set(How { shows_address: finding.finds().how.shows_address, ..how(every, strength) });
    can_begin(finding, permit.by(), who)?;
    let owner = if permit.by() == By::Agent { Owner::Agent(Text::of(who)) } else { Owner::Person };
    finding.begin(owner, &LastingYes::from_permit(permit));
    Ok(())
}

/// The options count at once. Whoever has the settings says it at the start, and whenever they may be others.
pub fn set(finding: &dyn Finding, options: &Options) {
    finding.set(How { shows_address: options.show_address, ..how(options.every, options.strength) });
}

fn how(every: Number<1, 10>, strength: Number<0, 6>) -> How {
    let number = |number: i32| u32::try_from(number).ok();
    How {
        every: number(every.get()).and_then(Seconds::new).unwrap_or_default(),
        strength: number(strength.get()).and_then(Strength::new).unwrap_or_default(),
        shows_address: false,
    }
}

/// Whether [`Work::Agree`](crate::Work::Agree) has something to do on a card that nobody looked at yet: the device has no
/// finder tag, and the card may, or the card does not have what changed here.
pub fn wants_card(finding: &dyn Finding) -> bool {
    let finds = finding.finds();
    finds.tag.is_none() || finds.is_ahead
}

/// Turns the beacon on or off for a program that asked for "find.start" or "find.stop". Whoever answers it does what the
/// shell wants beside the screen after that, and then [`answer`] says how it is. `who` is the name of the program.
pub fn turn<A: App>(shell: &mut Shell<A>, finding: &dyn Finding, is_on: bool, who: &str) -> Result<(), ProblemCode> {
    if is_on {
        can_begin(finding, By::Agent, who)?;
    }
    shell.turn_for_program(Beside::Beacon, is_on)
}

/// What a program that asked for one of these by name hears, once it was done. To save is a work of the area, which says
/// where the one is that was `replaced`, and [`turn`] does the other two. The battery is in percent.
pub fn answer(
    finding: &dyn Finding,
    battery: Option<u8>,
    replaced: &str,
    request: &Request<'_>,
    give: &mut dyn FnMut(Reply<'_>),
) -> Result<(), ProblemCode> {
    let finds = finding.finds();
    let network = finds.tag.as_ref().map(Tag::network);
    let address = finds.tag.as_ref().map(Tag::address);
    let (owner, program) = match &finds.owner {
        None => (FindStateOwner::Nobody, ""),
        Some(Owner::Person) => (FindStateOwner::Person, ""),
        Some(Owner::Agent(name)) => (FindStateOwner::Agent, name.as_str()),
    };
    let state = FindState {
        has_tag: finds.tag.is_some(),
        owner,
        program,
        silence: match finding.silent() {
            None => FindStateSilence::Nothing,
            Some(Silent::NoStack) => FindStateSilence::NoBluetooth,
            Some(Silent::CannotDoIt) => FindStateSilence::Cannot,
            Some(Silent::InUse) => FindStateSilence::InUse,
        },
        network: match network {
            None => FindNetwork::NotSaid,
            Some(Network::Apple) => FindNetwork::Apple,
            Some(Network::Samsung) => FindNetwork::Samsung,
            Some(Network::Tile) => FindNetwork::Tile,
        },
        address: address.as_ref().map_or(&[], |address| &address.0),
        // When the gauge does not know, nothing says that it is low.
        battery: match (network, Battery::of_percent(battery.unwrap_or(100))) {
            (Some(Network::Apple), Battery::Full) => FindStateBattery::Full,
            (Some(Network::Apple), Battery::Medium) => FindStateBattery::Medium,
            (Some(Network::Apple), Battery::Low) => FindStateBattery::Low,
            (Some(Network::Apple), Battery::Critical) => FindStateBattery::Critical,
            _ => FindStateBattery::Unsaid,
        },
        keys: if finds.tag.is_some() { finds.keys } else { 0 },
        old: if matches!(request, Request::FindSave(_)) { replaced } else { "" },
    };
    give(match request {
        Request::FindRead => Reply::FindRead(state),
        Request::FindStart => Reply::FindStart(state),
        Request::FindStop => Reply::FindStop(state),
        Request::FindSave(_) => Reply::FindSave(state),
        _ => return Err(ProblemCode::Unsupported),
    });
    Ok(())
}
