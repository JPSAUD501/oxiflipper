// SPDX-License-Identifier: GPL-3.0-only

//! The drivers of one area, put together for one work of a screen or for one command of the cable.
//!
//! Nobody else has them, so their code is not in the flash. Each set is a [piece](crate::piece) that comes from the card
//! before the work begins, and is in the arena beside the part that does it until that ends. What is done with a set comes
//! as a `dyn`, so the same piece is for whoever asks. What the drivers need beside the bench is there for as long, such as
//! the rings of the DMA.

use core::{alloc::Layout, marker::PhantomData, sync::atomic::AtomicU32};

use oxiflipper_firmware_modules::KeyPins;
use oxiflipper_modules::Refusal;
use oxiflipper_ports::{Coil, DoorReader, Pool, Power, SerialEar, Stop, Wires};
use oxiflipper_stays::Stays;
use oxiflipper_storage::Error;
use oxiflipper_ui::Ending;

use crate::{
    arena::{Arena, Block},
    card::Keeper,
    loader::Doing,
    piece::{Loaded, Piece, load, piece},
    rooms::Shelves,
    shared::Shared,
    signals::Rings,
};

mod chips;
mod coil;
mod contact;
mod door;
mod serial;

/// How many places the rings have for most of them. A signal of infrared with the shortest pulses, which are of 50 us, takes
/// 25 ms to fill them, and a key that talks by itself 30 ms.
pub const PLACES: usize = 512;

/// Where all of it comes from.
#[derive(Clone, Copy)]
pub struct Sets {
    pub shared: &'static Shared,
    pub shelves: &'static Shelves,
    pub arena: &'static Arena,
    pub keeper: &'static Keeper,
    pub random: &'static Pool,
}

/// Why nothing was done.
pub enum Lacks {
    Room,
    /// Who waited for the card or for the bench does not want it any more.
    Turn,
    /// Somebody else needed a pin of the header.
    Pin,
    /// The code of the drivers did not come.
    Code(Refusal<Error>),
}

// It says what is missing with numbers, and leads nowhere.
impl Stays for Lacks {}

/// How it ended, or why it did not begin.
pub type Done = Result<Ending, Lacks>;

/// What each of them has. Whoever gets it also has things of its own, which are there for longer than the set.
pub struct Rfid<'s, 'j> {
    pub coil: &'s mut dyn Coil,
    longer: PhantomData<&'s &'j ()>,
}

pub struct Ibutton<'s, 'j> {
    pub contact: &'s mut dyn KeyPins,
    pub power: &'s mut dyn Power,
    longer: PhantomData<&'s &'j ()>,
}

/// The two wires of I2C on the header.
pub struct Chips<'s, 'j> {
    pub wires: &'s mut dyn Wires,
    longer: PhantomData<&'s &'j ()>,
}

/// One of the serial ports of the header.
pub struct Serial<'s, 'j> {
    pub ear: &'s mut dyn SerialEar,
    longer: PhantomData<&'s &'j ()>,
}

/// A reader of doors on the header.
pub struct Door<'s, 'j> {
    pub reader: &'s mut dyn DoorReader,
    longer: PhantomData<&'s &'j ()>,
}

/// Each begins something with its set, or gives nothing when that has no memory.
type WithRfid<'j> = &'j mut dyn for<'s> FnMut(Rfid<'s, 'j>) -> Option<Doing<'s>>;
type WithIbutton<'j> = &'j mut dyn for<'s> FnMut(Ibutton<'s, 'j>) -> Option<Doing<'s>>;
type WithChips<'j> = &'j mut dyn for<'s> FnMut(Chips<'s, 'j>) -> Option<Doing<'s>>;
type WithSerial<'j> = &'j mut dyn for<'s> FnMut(Serial<'s, 'j>) -> Option<Doing<'s>>;
type WithDoor<'j> = &'j mut dyn for<'s> FnMut(Door<'s, 'j>) -> Option<Doing<'s>>;

struct CoilDriver;
piece!(CoilDriver, "coil.piece", owns "firmware/src/platform/sets/coil.rs");

// SAFETY: all that it takes of the bench goes back when it ends, and that is before its code goes.
unsafe impl Piece for CoilDriver {
    type Job<'j> = (Sets, &'j Stop, WithRfid<'j>);
    type Done = Done;

    async fn perform((sets, stop, does): Self::Job<'_>) -> Done {
        coil::drive(sets, stop, does).await
    }
}

struct ContactDriver;
piece!(ContactDriver, "contact.piece", owns "firmware/src/platform/sets/contact.rs");

// SAFETY: as above, and what its interrupts run is taken out of their places before that.
unsafe impl Piece for ContactDriver {
    type Job<'j> = (Sets, &'j Stop, WithIbutton<'j>);
    type Done = Done;

    async fn perform((sets, stop, does): Self::Job<'_>) -> Done {
        contact::drive(sets, stop, does).await
    }
}

struct ChipsDriver;
piece!(ChipsDriver, "chips.piece", owns "firmware/src/platform/sets/chips.rs");

// SAFETY: the pins go back when it ends, and what the bus needs of the interrupts is in the firmware.
unsafe impl Piece for ChipsDriver {
    type Job<'j> = WithChips<'j>;
    type Done = Done;

    async fn perform(does: Self::Job<'_>) -> Done {
        chips::drive(does).await
    }
}

struct SerialDriver;
piece!(SerialDriver, "serial.piece", owns "firmware/src/platform/sets/serial.rs");

// SAFETY: as above.
unsafe impl Piece for SerialDriver {
    type Job<'j> = WithSerial<'j>;
    type Done = Done;

    async fn perform(does: Self::Job<'_>) -> Done {
        serial::drive(does).await
    }
}

struct DoorDriver;
piece!(
    DoorDriver,
    "door.piece",
    owns "firmware/src/platform/sets/door.rs" "firmware/src/ports/reader.rs" "firmware/src/header/door.rs"
);

// SAFETY: as above, and what its interrupts run is taken out of their places before that.
unsafe impl Piece for DoorDriver {
    type Job<'j> = (Sets, &'j Stop, WithDoor<'j>);
    type Done = Done;

    async fn perform((sets, stop, does): Self::Job<'_>) -> Done {
        door::drive(sets, stop, does).await
    }
}

impl Sets {
    /// Each of these gives its set to `does`. It is there until the end of what that begins.
    pub async fn rfid<'j>(&self, stop: &'j Stop, does: WithRfid<'j>) -> Done {
        self.load::<CoilDriver>(stop).await?.perform((*self, stop, does)).await
    }

    pub async fn ibutton<'j>(&self, stop: &'j Stop, does: WithIbutton<'j>) -> Done {
        self.load::<ContactDriver>(stop).await?.perform((*self, stop, does)).await
    }

    pub async fn chips<'j>(&self, stop: &'j Stop, does: WithChips<'j>) -> Done {
        self.load::<ChipsDriver>(stop).await?.perform(does).await
    }

    pub async fn serial<'j>(&self, stop: &'j Stop, does: WithSerial<'j>) -> Done {
        self.load::<SerialDriver>(stop).await?.perform(does).await
    }

    pub async fn door<'j>(&self, stop: &'j Stop, does: WithDoor<'j>) -> Done {
        self.load::<DoorDriver>(stop).await?.perform((*self, stop, does)).await
    }

    /// Its code, beside what is open. What nobody uses of that goes first when there is no room.
    pub async fn load<P: Piece>(&self, stop: &Stop) -> Result<Loaded<P>, Lacks> {
        let brings = async || match load::<P>(self.arena, self.keeper).await {
            Err(Refusal::NoRoom) => {
                self.shelves.0.forget_codes();
                load::<P>(self.arena, self.keeper).await
            }
            brought => brought,
        };
        match stop.race(brings).await {
            Ok(brought) => brought.map_err(|why| if why == Refusal::NoRoom { Lacks::Room } else { Lacks::Code(why) }),
            Err(_) => Err(Lacks::Turn),
        }
    }

    /// Memory that the DMA goes round in.
    pub fn rings<const PLACES: usize>(&self) -> Option<Space<PLACES>> {
        let mut block = self.shelves.0.block_now(Layout::new::<Both<PLACES>>())?;
        block.bytes().fill(0);
        Some(Space(block))
    }
}

/// The two channels that every radio but Sub-GHz has, with their rings.
macro_rules! dma {
    ($bench:expr, $space:expr) => {
        $crate::signals::Dma {
            first: $bench.dma2_channel_1.reborrow(),
            second: $bench.dma2_channel_2.reborrow(),
            rings: $space.rings(),
        }
    };
}
pub(crate) use dma;

type Both<const PLACES: usize> = [[AtomicU32; PLACES]; 2];

pub struct Space<const PLACES: usize>(Block<'static>);

impl<const PLACES: usize> Space<PLACES> {
    pub fn rings(&mut self) -> Rings<'_> {
        // SAFETY: the block has the size and the alignment of them, nobody else has it, and every bit in it is one that they
        // can have.
        let both = unsafe { self.0.start().cast::<Both<PLACES>>().as_mut() };
        // SAFETY: whoever has them here is dropped with its future, and the turn with the bench, which stops the DMA, ends
        // before the block goes back.
        unsafe { Rings::lent(both) }
    }
}
