// SPDX-License-Identifier: GPL-3.0-only

use core::future::Future;

use oxiflipper_calls::{OnBluetooth, Wired, Writer};
use oxiflipper_kit::{Part, Refusal};

/// The radios, the readers, the cable and the pins, as whoever has their drivers gives them to an app. The app names what
/// it wants as a value, and only what it may do, and what can be done at all, gets here.
///
/// Whether something else has the part is for whoever is here to know, and so are the limits of the place and of the time.
/// Whoever is here also ends what goes on when the person leaves it, as [`Nature`](oxiflipper_kit::Nature) says, and says
/// so with [`Guest::leaves`](crate::Guest::leaves). When this is dropped, all that the app did is over.
///
/// What an answer has besides, as each message says, goes into `to`, which has room for the longest.
pub trait Drivers {
    /// Ends all that the app does with this part, also what it listens to.
    fn stop(&mut self, _part: Part) -> impl Future<Output = ()> {
        async {}
    }

    /// The pins on top, the buses on them and the 5 V.
    fn wired(&mut self, _ask: Wired<'_>, _to: &mut Writer<'_>) -> impl Future<Output = Result<(), Refusal>> {
        async { Err(Refusal::NotPossible) }
    }

    /// See [`answer_bluetooth`](oxiflipper_calls::answer_bluetooth).
    fn bluetooth(&mut self, _ask: OnBluetooth<'_>, _to: &mut Writer<'_>) -> impl Future<Output = Result<(), Refusal>> {
        async { Err(Refusal::NotPossible) }
    }
}

/// None of it is possible.
#[derive(Clone, Copy, Default, Debug)]
pub struct NoDrivers;

impl Drivers for NoDrivers {}
