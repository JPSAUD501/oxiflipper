// SPDX-License-Identifier: GPL-3.0-only

//! Cards and tags of 125 kHz.

use core::pin::pin;

use oxiflipper_firmware_modules::commands::{self as modules, Serves};
use oxiflipper_operations::{Absent, Family, RfidDrivers};
use oxiflipper_ports::Stop;

use super::{said, until_taken};
use crate::{
    platform::{
        commands::{Asked, Drivers, Ready, Served},
        sets,
    },
    ports::clock::Ticking,
};

/// Has those of a family there, and ends when they cannot come.
pub async fn bring((code, drivers, wanted): Asked<'_>) -> Absent {
    let store = drivers.store;
    let serves = pin!(async {
        let file = match wanted.family {
            Family::Rfid => modules::Rfid::FILE,
            Family::RfidWrites => modules::RfidWrites::FILE,
            Family::RfidActs => modules::RfidActs::FILE,
            Family::RfidRaw => modules::RfidRaw::FILE,
            _ => return Err(Absent::NoRoom),
        };
        let ready = code.ready(file).await?;
        if wanted.begins.is_none() {
            return ready.serve::<modules::RfidKit>(None).await;
        }
        serve(ready, drivers).await
    });
    until_taken(wanted, store, serves).await
}

async fn serve(ready: Ready, drivers: &mut Drivers) -> Served {
    let sets = drivers.sets(ready.code);
    let (card, random) = (drivers.desk.card(), drivers.random);
    let mut ready = Some(ready);
    let done = sets
        .rfid(&Stop::new(), &mut |sets::Rfid { coil, .. }| {
            let drivers = RfidDrivers { card, coil, random, clock: &Ticking };
            Some(ready.take()?.begin::<modules::RfidKit>(Some(drivers)))
        })
        .await;
    said(done)
}
