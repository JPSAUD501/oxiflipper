// SPDX-License-Identifier: GPL-3.0-only

//! What the firmware gives for it.

use core::{
    future::Future,
    task::{Context, Poll},
};

use oxiflipper_edges::Slot;
use oxiflipper_ibutton::{Chip, Told};
use oxiflipper_kit::{By, Pin, Refusal};
use oxiflipper_ports::{Card, Clock, Coil, Contact};

pub trait Host {
    /// The antenna, the contact, and the timers that both need, until it is dropped. Then all of it is at rest. A chip on
    /// a pin needs them too.
    type Bench;
    type Contact<'b>: Contact
    where
        Self: 'b;
    type Master: Master;
    type Chip: Served;

    fn clock(&self) -> &dyn Clock;

    /// A desk of its own.
    fn card(&self) -> &dyn Card;

    /// None while somebody else has it, or waits for it.
    fn try_bench(&self) -> Option<Self::Bench>;

    /// Ready once somebody else waits for the bench that was given here.
    fn wanted(&self) -> impl Future<Output = ()>;

    fn with_coil(&self, bench: &mut Self::Bench, work: impl AsyncFnOnce(&mut dyn Coil)) -> impl Future<Output = ()>;

    fn contact<'b>(&'b self, bench: &'b mut Self::Bench) -> Self::Contact<'b>;

    /// Whether [`open`](Self::open) needs the bench for this pin.
    fn is_on_bench(&self, pin: Pin) -> bool;

    /// Takes a pin to ask the chips on it, and leaves the wire high. Whoever has the pin and can do without it lets go of
    /// it first, so this may take a while.
    fn open(&self, pin: Pin, bench: Option<Self::Bench>) -> impl Future<Output = Result<Self::Master, Refusal>>;

    /// Is this chip on a pin. [`Refusal::NotPossible`] is a pin that cannot hear when it falls.
    fn be(&self, pin: Pin, bench: Self::Bench, chip: &Chip) -> impl Future<Output = Result<Self::Chip, Refusal>>;
}

/// Asks the chips on a wire, until it is dropped. Then the wire is let go of.
pub trait Master {
    /// Does it, and says whether the wire was high at the look. Without a look it says yes.
    fn slot(&mut self, slot: Slot) -> impl Future<Output = bool>;

    /// Ready once somebody else has the pin, and says who.
    fn poll_lost(&mut self, cx: &mut Context<'_>) -> Poll<By>;
}

/// The device is a chip, until this is dropped.
pub trait Served {
    /// See [`Chip::say`].
    fn say(&mut self, code: u8, says: &[u8]) -> bool;

    /// What a master told it, or wakes the one who asked when it does.
    fn poll_told(&mut self, cx: &mut Context<'_>) -> Poll<Heard>;

    /// See [`Master::poll_lost`]. Another task may ask it than the one that asks [`poll_told`](Self::poll_told).
    fn poll_lost(&mut self, cx: &mut Context<'_>) -> Poll<By>;
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Heard {
    Told(Told),
    /// There were more than anybody took.
    Lost,
}
