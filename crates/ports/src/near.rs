// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_nfc::{Card, Reader, a};
use oxiflipper_stays::Stays;

use crate::Permit;

/// The radio of cards that are held to the device, at 13.56 MHz.
///
/// Both sides of it are one long wait, and the driver does what is due in microseconds in between. So it is not made of
/// small questions as the other ports are, and whoever uses it is generic over it. Each wait can be dropped: the field is
/// off then, and what a reader or a card learned until there is still in it.
pub trait Near {
    /// Lets a reader talk to what is on the back, until it has nothing more to say.
    fn talk(&mut self, reader: &mut dyn Reader) -> impl Future<Output = Result<(), NearFault>>;

    /// The device is this card, until somebody drops the wait or the chip fails.
    ///
    /// A card has microseconds for an answer, so it runs in an interrupt, while the job waits in its task. It is there
    /// before and after, so it can hold what it likes, as long as that is [`Send`]: what it shares with the job meanwhile
    /// has a lock. Nothing in it can wait, and what it does keeps every task waiting. It gets its random numbers through
    /// [`Card::stir`].
    fn act(
        &mut self,
        permit: &impl Permit,
        guise: &Guise,
        card: &mut (dyn Card + Send),
    ) -> impl Future<Output = NearFault>;
}

/// Whoever has it lends it.
impl<N: Near> Near for &mut N {
    fn talk(&mut self, reader: &mut dyn Reader) -> impl Future<Output = Result<(), NearFault>> {
        N::talk(self, reader)
    }

    fn act(
        &mut self,
        permit: &impl Permit,
        guise: &Guise,
        card: &mut (dyn Card + Send),
    ) -> impl Future<Output = NearFault> {
        N::act(self, permit, guise, card)
    }
}

/// What a reader sees before the card says anything. The chip answers that part by itself.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Guise {
    A(a::Identity),
    /// The numbers go over the air as they are here.
    F {
        system: [u8; 2],
        /// The standard calls it IDm.
        number: [u8; 8],
        /// The standard calls it PMm.
        abilities: [u8; 8],
    },
    V,
}

/// Why the chip cannot go on. What goes wrong with a card is not here.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum NearFault {
    /// Nothing goes over the wires to it.
    Bus,
    /// Something else answers, or nothing.
    WrongChip,
    /// Its crystal does not start.
    Oscillator,
    /// It does not say that it did what it was told to.
    Stuck,
}
