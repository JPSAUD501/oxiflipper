// SPDX-License-Identifier: GPL-3.0-only

//! The keys that are touched.

use core::pin::pin;

use oxiflipper_firmware_modules::commands::{self as modules, Serves};
use oxiflipper_operations::{Absent, ContactsDrivers};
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
        let file = modules::Ibutton::FILE;
        let ready = code.ready(file).await?;
        if wanted.begins.is_none() {
            return ready.serve::<modules::IbuttonKit>(None).await;
        }
        serve(ready, drivers).await
    });
    until_taken(wanted, store, serves).await
}

async fn serve(ready: Ready, drivers: &mut Drivers) -> Served {
    let sets = drivers.sets(ready.code);
    let card = drivers.desk.card();
    let mut ready = Some(ready);
    let done = sets
        .ibutton(&Stop::new(), &mut |sets::Ibutton { contact, power, .. }| {
            let drivers = ContactsDrivers { card, contact, power, clock: &Ticking };
            Some(ready.take()?.begin::<modules::IbuttonKit>(Some(drivers)))
        })
        .await;
    said(done)
}
