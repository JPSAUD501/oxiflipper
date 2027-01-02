// SPDX-License-Identifier: GPL-3.0-only

use core::convert::Infallible;
use core::future::Future;

use oxiflipper_files as files;
use oxiflipper_kit::{Ban, Missing, Radio as Wanted, Refusal, Tuning};
pub(crate) use oxiflipper_ports::Air;
use oxiflipper_ports::codes;
use oxiflipper_ports::{self as ports, Antenna, Barred, Ear, Emitter, Limits, Permit, Region, Untuned};
use oxiflipper_signal::Pulse;
use oxiflipper_storage as storage;

/// The hardware, which is only lent. Each of these takes it, does the work with it, and leaves it at rest.
///
/// The error is that somebody else has it, or that somebody else needs it more. Then the work is dropped wherever it is.
pub trait Parts {
    fn light(
        &mut self,
        work: impl AsyncFnOnce(&mut dyn Ear, &mut dyn Emitter),
    ) -> impl Future<Output = Result<(), Refusal>>;

    /// With the radio outside only where this may be about it.
    fn radio(
        &mut self,
        from: Antenna,
        work: impl AsyncFnOnce(&mut dyn Air),
    ) -> impl Future<Output = Result<(), Refusal>>;

    /// The radio that the person chose in the settings.
    fn chosen(&self) -> Antenna;
}

/// Decrypts one block after the other, as [`Cipher::decrypt`](codes::Cipher::decrypt).
pub trait Opens {
    fn decrypt(&mut self, block: [u32; 4]) -> [u32; 4];
}

/// The key of the chip that the secrets of the makers are encrypted with.
pub trait Vault {
    type Opened<'v>: Opens
    where
        Self: 'v;

    /// None is that there is no such key.
    fn open(&self) -> impl Future<Output = Option<Self::Opened<'_>>>;
}

/// Where and how much the device may send. The drivers ask the same again as each signal begins, so this is only to say it
/// before that.
pub trait Rules {
    /// How far the person lets the device go.
    fn limits(&self) -> Limits;

    fn may_send(&self, hertz: u32) -> Result<(), Barred>;

    fn region(&self) -> Option<Region>;
}

/// The sandbox lets nothing get here that sends without the key of a person.
pub(crate) struct Pressed;

impl Permit for Pressed {}

pub(crate) const fn antenna(wanted: Wanted, chosen: Antenna) -> Antenna {
    match wanted {
        Wanted::Chosen => chosen,
        Wanted::Inside => Antenna::Inside,
        Wanted::Outside => Antenna::Outside,
    }
}

pub(crate) fn tuning(on: &Tuning, chosen: Antenna) -> ports::Tuning<'_> {
    ports::Tuning {
        hertz: on.frequency,
        registers: on.preset.registers().bytes(),
        from: antenna(on.radio, chosen),
        is_isolated: false,
        copies: ports::Copies::default(),
    }
}

/// The shortest pulse of an app, in microseconds. Neither the radio nor the light makes much of a shorter one, and one of
/// no length at all would never be over.
pub(crate) const SHORTEST: u32 = 10;

pub(crate) fn stretched(pulse: Pulse) -> Pulse {
    Pulse::new(pulse.level(), pulse.length().max(SHORTEST))
}

/// Why something is not done, for the app.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Trouble(pub Refusal);

const NO_FILE: Trouble = Trouble(Refusal::Missing(Missing::File));

impl From<Barred> for Trouble {
    fn from(barred: Barred) -> Self {
        Self(match barred {
            Barred::Region | Barred::Usual | Barred::NoRegion => Refusal::NotAllowed(Ban::Region),
            Barred::TimeUp { minutes } => Refusal::NotAllowed(Ban::Airtime { minutes }),
            Barred::OutOfReach => Refusal::NotPossible,
        })
    }
}

impl From<Untuned> for Trouble {
    fn from(untuned: Untuned) -> Self {
        Self(match untuned {
            Untuned::NoModule => Refusal::Missing(Missing::Radio),
            Untuned::NoRadio | Untuned::OutOfReach | Untuned::BadRegisters => Refusal::NotPossible,
        })
    }
}

impl From<storage::Error> for Trouble {
    fn from(_: storage::Error) -> Self {
        NO_FILE
    }
}

impl From<files::Error> for Trouble {
    fn from(_: files::Error) -> Self {
        NO_FILE
    }
}

impl From<codes::Refused> for Trouble {
    fn from(refused: codes::Refused) -> Self {
        use codes::Refused::{CannotBeSent, NoMaker, NoSeed, NoSuchButton, NoTable};
        match refused {
            CannotBeSent | NoSuchButton => Self(Refusal::NotPossible),
            NoMaker | NoSeed | NoTable => NO_FILE,
        }
    }
}

impl From<Infallible> for Trouble {
    fn from(never: Infallible) -> Self {
        match never {}
    }
}
