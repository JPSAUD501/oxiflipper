// SPDX-License-Identifier: GPL-3.0-only

//! Which driver is behind each port of `crates/ports`, in one place.
//!
//! What lasts for as long as the device is on is in [`Given`]. The rest a job makes for itself from the parts that it has
//! its turn with, so that it is all at rest once the job is over:
//!
//! | Port | Behind it | From |
//! | --- | --- | --- |
//! | `Person` | [`person::Person`](super::person::Person) | nothing |
//! | `Backlight` | [`backlight::Backlight`](super::backlight::Backlight) | nothing |
//! | `Ear` | [`ear::InfraredEar`](super::ear::InfraredEar) | the bench |
//! | `Emitter` | [`emitter::InfraredLight`](super::emitter::InfraredLight) | the bench |
//! | `Near` as a reader | [`near::Antenna`](super::near::Antenna) | the bench |
//! | `DoorReader` | [`reader::DoorPort`](super::reader::DoorPort) | the header, the bench and the serial port |
//! | `Beacons` for a guest | [`beacons::OfGuest`](super::beacons::OfGuest) | the roles of Bluetooth |
//!
//! `Pins`, `Power`, `Modules` and `Near` as a card have nobody behind them. None of them can say that it is not there, so
//! there is no pretended one: what needs one of them does not open until its driver is here.

use core::task::{Context, Poll};

use oxiflipper_ports::{Battery, Clock, Deed, KeyDesk, LinkTrouble, Links, Log, Peer, Random, Store, Which};

use super::{files::OwnDesk, links::Programs};
use crate::{
    arena::Arena,
    placed::Placed,
    platform::{
        beacon::Finder,
        cable::{Role, Stage, Users},
        roles::Roles,
    },
    shared::Shared,
};

/// What each job in front may ask of the device.
#[expect(dead_code, reason = "no area that is open has work")]
pub struct Given {
    /// The turns with every part that more than one driver uses.
    pub shared: &'static Shared,
    pub clock: &'static dyn Clock,
    pub battery: &'static dyn Battery,
    pub log: &'static dyn Log,
    /// What has to outlive a restart. Whoever has the shell keeps the settings.
    pub store: &'static dyn Store,
    pub random: &'static dyn Random,
    /// The keys that nobody can read. One question at a time, and this is the desk of the job in front.
    pub cipher: &'static KeyDesk,
    /// The files, by the desk of the job in front.
    pub card: OwnDesk,
    pub links: &'static dyn Links,
    /// Whoever wants to be something on the cable claims it here.
    pub cable: &'static Users,
    /// For whoever takes the radio of the second core.
    pub roles: &'static Roles,
    /// The beacon by which the person finds the device.
    pub finder: &'static Finder<'static>,
}

/// Who answers for a part of the device that is not there.
pub struct Absent;

/// No program can link to the device.
impl Programs for Absent {
    fn program(&self, _: usize) -> Option<Peer> {
        None
    }

    fn at_the_cable(&self) -> Option<Peer> {
        None
    }

    fn changes(&self, _: &Context<'_>) -> u32 {
        0
    }

    fn ask_again(&self) {}

    fn poll_deed(&self, _: &mut Context<'_>, _: Option<&str>, _: usize, _: &mut dyn FnMut(Deed)) -> Poll<usize> {
        Poll::Ready(0)
    }

    fn poll_forget(&self, _: &mut Context<'_>, which: Which) -> Poll<Result<(), LinkTrouble>> {
        Poll::Ready(match which {
            Which::All => Ok(()),
            Which::One(_) => Err(LinkTrouble::NotFound),
        })
    }

    fn poll_free(&self, _: &mut Context<'_>, _: &str) -> Poll<Result<(), LinkTrouble>> {
        Poll::Ready(Err(LinkTrouble::NotFound))
    }
}

/// There is no command line yet, so the cable is closed while no job wants it, and nobody asks for this.
impl Role for Absent {
    fn play<'s>(&'s self, _: Stage<'s>, _: &'s Arena) -> Option<Placed<'s>> {
        None
    }
}
