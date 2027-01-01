// SPDX-License-Identifier: GPL-3.0-only

//! The commands about the device and its files. They take nothing that somebody else could have, so they need no turn and
//! no job.

use oxiflipper_app::Needs;
use oxiflipper_console::{Commands, Either};
use oxiflipper_device::{AboutCommands, Card, Device, DeviceCommands, FileCommands};

use crate::{Calls, Takes};

/// `storage`, for as long as this is there.
pub async fn serve_files(calls: &Calls, card: impl Card) -> ! {
    calls.meeting.serve(&mut FileCommands::new(card)).await
}

/// The commands about the device, for as long as this is there.
pub async fn serve_device(calls: &Calls, device: impl Device + Clone, card: impl Card) -> ! {
    calls.meeting.serve(&mut (DeviceCommands::new(device.clone()), AboutCommands::new(device, card))).await
}

impl<C: Card> Takes for FileCommands<C> {
    fn needs(_: &Self::Run) -> Option<Needs> {
        None
    }
}

impl<D: Device> Takes for DeviceCommands<D> {
    fn needs(_: &Self::Run) -> Option<Needs> {
        None
    }
}

impl<D: Device, C: Card> Takes for AboutCommands<D, C> {
    fn needs(_: &Self::Run) -> Option<Needs> {
        None
    }
}

impl<A: Takes, B: Takes> Takes for (A, B) {
    fn needs(run: &<Self as Commands>::Run) -> Option<Needs> {
        match run {
            Either::First(run) => A::needs(run),
            Either::Second(run) => B::needs(run),
        }
    }

    fn goes_on(run: &<Self as Commands>::Run) -> bool {
        match run {
            Either::First(run) => A::goes_on(run),
            Either::Second(run) => B::goes_on(run),
        }
    }
}
