// SPDX-License-Identifier: GPL-3.0-only

use core::convert::Infallible;
use core::future::Future;

pub use oxiflipper_edges::Hold;
/// A key, as whoever pulls the wire sees it.
pub use oxiflipper_edges::Key as Answering;
use oxiflipper_signal::Pulse;

use crate::{Ear, Fault, Late, Permit};

/// The pins that a contact key is held to. It is one wire that anybody can pull low, so whoever has it does one of these
/// at a time.
///
/// It is not a `dyn`, as the other ports are, because each wait has a driver in it that does what is due in microseconds. So
/// whoever has the drivers begins it for code that is somewhere else (docs/architecture/modules.md). What it gets is a `dyn`,
/// and has to be: the key of such code answers in an interrupt of the driver.
pub trait Contact {
    /// Pulls the wire once, and says whether it was high at the look. Without a look it says yes.
    fn pull(&mut self, pull: Pull) -> impl Future<Output = bool>;

    /// Is a key for whoever pulls the wire, until this is dropped.
    fn be(&mut self, permit: &dyn Permit, key: &mut (dyn Answering + Send)) -> impl Future<Output = Infallible>;

    /// Is a key that talks by itself: it says all of these pulses, and lets go of the wire while one is high.
    fn talk(
        &mut self,
        permit: &dyn Permit,
        pulses: &mut dyn Iterator<Item = Pulse>,
    ) -> impl Future<Output = Result<(), Late>>;

    /// Hears the keys that talk by themselves.
    fn ear(&mut self) -> &mut dyn Ear;

    /// Why pin 1 has no 5 V, which it should have while this pulls the wire. It goes on without them, because most keys need
    /// none. One that does looks like no key at all, or one that cannot be written.
    fn fault(&self) -> Option<Fault>;
}

/// What the wire does next, in microseconds. It may stay high for longer than `rest` asks.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Pull {
    /// Not at all when it is zero: this is only a look.
    pub low: u32,
    /// When to look at the wire, counted from when it was let go.
    pub look: Option<u32>,
    /// For how long nothing happens after that.
    pub rest: u32,
}
