// SPDX-License-Identifier: GPL-3.0-only

//! What has no radio of its own, or asks the second core for it: Bluetooth, the speaker, the pins and the copies of the
//! settings.

use core::pin::pin;

use oxiflipper_firmware_modules::commands::{self as modules, LentTests, Serves};
use oxiflipper_operations::{Absent, BuzzerDrivers, Family, PinsDrivers, Wanted};
use oxiflipper_ports::Stop;

use super::{said, until_taken};
use crate::{
    platform::{
        commands::{Asked, Code, Drivers, Ready, Served, updates},
        sets::{self, find_room},
    },
    ports::{buzzer::Buzzer, clock::Ticking, tester::Testing},
    speaker::Tones,
    wait_room::WaitRoom,
};

/// Has those of a family there, and ends when they cannot come.
pub async fn bring(asked: Asked<'_>) -> Absent {
    if asked.2.family == Family::Copies {
        return copies(asked).await;
    }
    let (code, drivers, wanted) = asked;
    let store = drivers.store;
    let serves = pin!(async {
        match wanted.family {
            Family::Bluetooth => bluetooth(code.ready(modules::Bluetooth::FILE).await?, drivers).await,
            Family::Buzzer => buzzer(code.ready(modules::Buzzer::FILE).await?, drivers, wanted).await,
            Family::Pins => pins(code.ready(modules::Pins::FILE).await?, drivers, wanted).await,
            _ => Err(Absent::NoRoom),
        }
    });
    until_taken(wanted, store, serves).await
}

async fn bluetooth(ready: Ready, drivers: &mut Drivers) -> Served {
    let Code { shelves, arena, .. } = ready.code;
    let room = find_room(shelves, || WaitRoom::new(arena)).ok_or(Absent::NoRoom)?;
    let mut testing = Testing::new(&mut drivers.tester, room);
    ready.serve::<modules::BluetoothKit>(LentTests(&mut testing)).await
}

async fn buzzer(ready: Ready, drivers: &mut Drivers, wanted: Wanted) -> Served {
    if wanted.begins.is_none() {
        return ready.serve::<modules::BuzzerKit>(None).await;
    }
    let mut turn = drivers.shared.speaker.take().await;
    let speaker = &mut *turn;
    let mut pin = speaker.pin.lend();
    let mut buzzer = Buzzer::new(Tones::new(speaker.timer.reborrow(), pin.pin()));
    ready.serve::<modules::BuzzerKit>(Some(BuzzerDrivers { speaker: &mut buzzer, clock: &Ticking })).await
}

/// The pins themselves are with who keeps them, and stay as they are when their command is over.
async fn pins(ready: Ready, drivers: &mut Drivers, wanted: Wanted) -> Served {
    if wanted.needs.is_none() {
        return ready.serve::<modules::PinsKit>(None).await;
    }
    let sets = drivers.sets(ready.code);
    let mut ready = Some(ready);
    let done = sets
        .header(sets::Which::Wires, &Stop::new(), &mut |sets::Header { driver, .. }| {
            let sets::OnHeader::Wires(wires) = driver else { return None };
            Some(ready.take()?.begin::<modules::PinsKit>(Some(PinsDrivers { wires, clock: &Ticking })))
        })
        .await;
    said(done)
}

async fn copies(asked: Asked<'_>) -> Absent {
    let code = asked.0;
    updates(asked, async |drivers| code.ready(modules::Copies::FILE).await?.serve::<modules::CopiesKit>(drivers).await)
        .await
}
