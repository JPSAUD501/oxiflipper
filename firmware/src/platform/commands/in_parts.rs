// SPDX-License-Identifier: GPL-3.0-only

//! The commands that are parts, each with the drivers of its radio. One file here has those of one radio, and in the
//! finished firmware it is a piece of its own: nobody needs it without the card that the parts are on, and the largest
//! parts have no room beside the drivers of every radio.

pub mod ibutton;
pub mod infrared;
pub mod nfc;
pub mod others;
pub mod rfid;
pub mod subghz;

use oxiflipper_operations::{Absent, Wanted};
use oxiflipper_whole::Kind;

use super::{Code, Drivers, Served, Serving, until_the_end, why};
use crate::{
    platform::{
        ending,
        sets::{Done, Lacks, Sets},
    },
    ports::store::Store,
    power,
};

/// Has commands there, and what they need of the device quiet, and ends when they cannot come.
async fn until_taken(wanted: Wanted, store: &Store, serves: Serving<'_>) -> Absent {
    // Nothing begins once the device ends, and the end waits for what goes on.
    let Some(_working) = ending::begin(Kind::Job) else { return Absent::Ends };
    // The charger is heard on every antenna, and an erase of the flash stops this core for longer than a signal waits.
    let has_bench = wanted.needs.is_some_and(|needs| needs.has_bench());
    let _quiet = has_bench.then(|| (power::pause_charging(), store.hold_still()));
    until_the_end(false, serves).await
}

impl Drivers {
    fn sets(&self, code: Code) -> Sets {
        let Code { shelves, arena, keeper, .. } = code;
        Sets { shared: self.shared, shelves, arena, keeper, random: self.random }
    }
}

const fn why_not(lacks: Lacks) -> Absent {
    match lacks {
        Lacks::Room => Absent::NoRoom,
        // Who needs a pin or the bench more gets it, and then this is over.
        Lacks::Turn | Lacks::Pin => Absent::Busy,
        Lacks::Code(refusal) => why(refusal),
    }
}

/// What a command says that had a set of drivers. It never leaves by itself.
fn said(done: Done) -> Served {
    Err(done.map_or_else(why_not, |_| Absent::Unread))
}
