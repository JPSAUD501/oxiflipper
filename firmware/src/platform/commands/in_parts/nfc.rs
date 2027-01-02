// SPDX-License-Identifier: GPL-3.0-only

//! Cards of 13.56 MHz.

use core::{alloc::Layout, pin::pin};

use oxiflipper_area_nfc::{Ports, Role};
use oxiflipper_firmware_modules::commands::{self as modules, CardJob, LentAntenna, Serves};
use oxiflipper_operations::{Absent, CardDesk, CardWork, Family, NfcDrivers, NfcFileDrivers};
use oxiflipper_ports::{Card, Files, Pool, Stop};

use super::{said, until_taken, why_not};
use crate::{
    kept::Kept,
    platform::{
        commands::{Asked, Code, Drivers, Ready, Served},
        sets,
    },
    ports::clock::Ticking,
};

/// Has those of a family there, and ends when they cannot come.
pub async fn bring((code, drivers, wanted): Asked<'_>) -> Absent {
    let store = drivers.store;
    let serves = pin!(async {
        let file = match wanted.family {
            Family::Nfc => modules::Nfc::FILE,
            Family::NfcPages => modules::NfcPages::FILE,
            _ => return serve_files(code, drivers).await,
        };
        let ready = code.ready(file).await?;
        if wanted.begins.is_none() {
            return ready.serve::<modules::NfcKit>(None).await;
        }
        serve(ready, drivers).await
    });
    until_taken(wanted, store, serves).await
}

fn ports<'p>(card: &'p dyn Card, near: LentAntenna<'p>, random: &'p Pool) -> Ports<'p, LentAntenna<'p>> {
    Ports { files: Files::new(card), near, clock: &Ticking, ticks: &Ticking, random }
}

async fn serve(ready: Ready, drivers: &mut Drivers) -> Served {
    let sets = drivers.sets(ready.code);
    let (card, random) = (drivers.desk.card(), drivers.random);
    let mut ready = Some(ready);
    let done = sets
        .nfc(Role::Reader, &Stop::new(), &mut |sets::Nfc { antenna, .. }| {
            let drivers = NfcDrivers { card, near: antenna, random, clock: &Ticking, ticks: &Ticking };
            Some(ready.take()?.begin::<modules::NfcKit>(Some(drivers)))
        })
        .await;
    said(done)
}

/// These leave while a part does what they want with a card, because the largest of those parts has no room beside them.
/// The card itself stays, so its memory comes first.
async fn serve_files(code: Code, drivers: &mut Drivers) -> Served {
    let sets = drivers.sets(code);
    let (card, random) = (drivers.desk.card(), drivers.random);
    let place = code.shelves.0.block_now(Layout::new::<CardDesk>()).ok_or(Absent::NoRoom)?;
    let mut desk = Kept::inside(place, CardDesk::default).ok_or(Absent::NoRoom)?;
    loop {
        let commands = NfcFileDrivers { card, clock: &Ticking, desk: &mut desk };
        code.ready(modules::NfcFiles::FILE).await?.begin::<modules::NfcFilesKit>(commands).await;
        let ready = code.ready(modules::file_of(desk.wants().ok_or(Absent::Unread)?)).await?;
        desk.work(code.calls, &Ticking, async |one: CardWork<'_>| {
            let stop = one.stop;
            let Some(role) = one.work.role() else {
                let ports = ports(card, LentAntenna::Nothing, random);
                return Ok(ready.begin::<modules::CardWorksKit>(CardJob { one, ports }).await);
            };
            let mut job = Some((ready, one));
            sets.nfc(role, stop, &mut |sets::Nfc { antenna, .. }| {
                let (ready, one) = job.take()?;
                Some(ready.begin::<modules::CardWorksKit>(CardJob { one, ports: ports(card, antenna, random) }))
            })
            .await
            .map_err(why_not)
        })
        .await?;
    }
}
