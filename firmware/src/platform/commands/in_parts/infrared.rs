// SPDX-License-Identifier: GPL-3.0-only

//! Infrared, which has its remotes and its files in parts of their own.

use core::pin::pin;

use oxiflipper_firmware_modules::commands::{self as modules, Serves};
use oxiflipper_operations::{Absent, Family, InfraredDrivers, InfraredLight, Wanted};
use oxiflipper_ports::Stop;

use super::{said, until_taken};
use crate::{
    platform::{
        commands::{Asked, Drivers, Ready, Served},
        sets,
    },
    ports::{clock::Ticking, pins},
};

/// Has those of a family there, and ends when they cannot come.
pub async fn bring((code, drivers, wanted): Asked<'_>) -> Absent {
    let store = drivers.store;
    let serves = pin!(async {
        let file = match wanted.family {
            Family::Infrared => modules::Infrared::FILE,
            Family::InfraredUniversal => modules::InfraredUniversal::FILE,
            Family::InfraredFiles => modules::InfraredFiles::FILE,
            _ => return Err(Absent::NoRoom),
        };
        let ready = code.ready(file).await?;
        if wanted.begins.is_none() {
            return ready.serve::<modules::InfraredKit>(None).await;
        }
        serve(ready, drivers, wanted).await
    });
    until_taken(wanted, store, serves).await
}

async fn serve(ready: Ready, drivers: &mut Drivers, wanted: Wanted) -> Served {
    let sets = drivers.sets(ready.code);
    let card = drivers.desk.card();
    if wanted.needs.is_none() {
        let kept = pins::Kept::new("Infrared", None);
        let drivers = InfraredDrivers { card, light: None, pins: &mut &kept, clock: &Ticking };
        return ready.serve::<modules::InfraredKit>(Some(drivers)).await;
    }
    let mut ready = Some(ready);
    let done = sets
        .infrared(&Stop::new(), &mut |sets::Infrared { ear, emitter, light, power, pins, .. }| {
            let light = Some(InfraredLight { ear, emitter, light, power });
            let drivers = InfraredDrivers { card, light, pins, clock: &Ticking };
            Some(ready.take()?.begin::<modules::InfraredKit>(Some(drivers)))
        })
        .await;
    said(done)
}
