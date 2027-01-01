// SPDX-License-Identifier: GPL-3.0-only

//! Sub-GHz.

use core::pin::pin;

use oxiflipper_app::Needs;
use oxiflipper_app_air::Parts;
use oxiflipper_firmware_modules::commands::{self as modules, Serves};
use oxiflipper_operations::{Absent, Family, SubGhzDrivers, Wanted};
use oxiflipper_ports::Antenna;

use super::until_taken;
use crate::{
    platform::{
        commands::{Asked, Drivers, Ready, Served},
        guise,
        sets::PLACES,
    },
    ports::{app_air::ForApps, clock::Ticking, codes::Codes, makers::Makers},
};

/// Has those of a family there, and ends when they cannot come.
pub async fn bring((code, drivers, wanted): Asked<'_>) -> Absent {
    let store = drivers.store;
    let serves = pin!(async {
        let file = match wanted.family {
            Family::Subghz => modules::Subghz::FILE,
            Family::SubghzSends => modules::SubghzSends::FILE,
            Family::SubghzFiles => modules::SubghzFiles::FILE,
            Family::SubghzChat => modules::SubghzChat::FILE,
            Family::SubghzKeys => modules::SubghzKeys::FILE,
            _ => return Err(Absent::NoRoom),
        };
        let ready = code.ready(file).await?;
        if wanted.begins.is_none() {
            return ready.serve::<modules::SubghzKit>(None).await;
        }
        serve(ready, drivers, wanted).await
    });
    until_taken(wanted, store, serves).await
}

async fn serve(ready: Ready, drivers: &mut Drivers, wanted: Wanted) -> Served {
    let sets = drivers.sets(ready.code);
    let Drivers { shared, desk, random, identity, law, choices, .. } = drivers;
    let mut cipher = match wanted.family {
        Family::SubghzKeys => Makers::to_make(shared).await.ok_or(Absent::NoKey)?,
        _ => Makers::to_read(shared).await,
    };
    let seen = guise::seen(identity);
    let (card, random, name) = (desk.card(), *random, seen.name().unwrap_or("Flipper"));
    let (cipher, codes, clock) = (&mut cipher, &mut Codes::default(), &Ticking);
    let Some(needs) = wanted.needs else {
        let with = SubGhzDrivers { card, radio: None, cipher, codes, random, clock, name };
        return ready.serve::<modules::SubghzKit>(Some(with)).await;
    };
    let from = if needs == Needs::SUBGHZ_OUTSIDE { Antenna::Outside } else { Antenna::Inside };
    let mut space = sets.rings::<PLACES>().ok_or(Absent::NoRoom)?;
    let mut served = Err(Absent::Busy);
    let mut parts = ForApps::new("Command line", shared, space.rings(), law, choices);
    // Who needs the radio more gets it, and then this is over.
    let _ = parts
        .radio(from, async |radio| {
            let with = SubGhzDrivers { card, radio: Some(radio), cipher, codes, random, clock, name };
            served = ready.serve::<modules::SubghzKit>(Some(with)).await;
        })
        .await;
    served
}
