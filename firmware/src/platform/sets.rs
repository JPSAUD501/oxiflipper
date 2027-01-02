// SPDX-License-Identifier: GPL-3.0-only

//! The drivers of one area, put together for one work of a screen or for one command of the cable.
//!
//! Nobody else has them, so their code is not in the flash. Each set is a [piece](crate::piece) that comes from the card
//! before the work begins, and is in the arena beside the part that does it until that ends. What is done with a set comes
//! as a `dyn`, so the same piece is for whoever asks. What the drivers need beside the bench is there for as long, such as
//! the rings of the DMA.

use core::{
    alloc::Layout,
    cell::Cell,
    marker::PhantomData,
    sync::atomic::{AtomicU16, AtomicU32},
};

use oxiflipper_area_infrared::Light;
use oxiflipper_area_nfc::Role;
use oxiflipper_firmware_modules::{KeyPins, LentAntenna};
use oxiflipper_modules::Refusal;
use oxiflipper_ports::{Coil, DoorReader, Ear, Emitter, Pins, Pool, Power, SerialBridge, SerialEar, Stop, Wires};
use oxiflipper_stays::Stays;
use oxiflipper_storage::Error;
use oxiflipper_ui::Ending;

use crate::{
    arena::{Arena, Block},
    bench::Bench,
    card::Keeper,
    loader::Doing,
    piece::{Brought, Loaded, Name, Performs, Piece, bring, piece},
    rooms::Shelves,
    shared::Shared,
    signals::Rings,
    turns::Turn,
};

mod chips;
mod coil;
mod contact;
mod door;
mod infrared;
mod nfc;
mod nfc_card;
mod serial;

/// How many places the rings have for most of them. A signal of infrared with the shortest pulses, which are of 50 us, takes
/// 25 ms to fill them, a key that talks by itself 30 ms, and the pauses of a reader of ISO15693 10 ms.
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
pub struct Infrared<'s, 'j> {
    pub ear: &'s mut dyn Ear,
    pub emitter: &'s mut dyn Emitter,
    /// The emitter looks at it each time that it starts.
    pub light: &'s Cell<Light>,
    pub power: &'s mut dyn Power,
    pub pins: &'s mut dyn Pins,
    longer: PhantomData<&'s &'j ()>,
}

pub struct Nfc<'s, 'j> {
    pub antenna: LentAntenna<'s>,
    longer: PhantomData<&'s &'j ()>,
}

pub struct Rfid<'s, 'j> {
    pub coil: &'s mut dyn Coil,
    longer: PhantomData<&'s &'j ()>,
}

pub struct Ibutton<'s, 'j> {
    pub contact: &'s mut dyn KeyPins,
    pub power: &'s mut dyn Power,
    longer: PhantomData<&'s &'j ()>,
}

/// What a work has of the header beside the pins themselves, which is one of these.
pub struct Header<'s, 'j> {
    pub driver: OnHeader<'s>,
    longer: PhantomData<&'s &'j ()>,
}

pub enum OnHeader<'s> {
    /// The two of I2C.
    Wires(&'s mut dyn Wires),
    /// One of the serial ports.
    Ear(&'s mut dyn SerialEar),
    /// A reader of doors.
    Reader(&'s mut dyn DoorReader),
    /// The adapter to USB. Whoever has the role of the cable for it [brings](Sets::run) this one.
    Bridge(&'s mut dyn SerialBridge),
}

impl<'s> From<OnHeader<'s>> for Header<'s, '_> {
    fn from(driver: OnHeader<'s>) -> Self {
        Self { driver, longer: PhantomData }
    }
}

#[derive(Clone, Copy)]
pub enum Which {
    Wires,
    Ear,
    Reader,
}

/// Each begins something with its set, or gives nothing when that has no memory.
type WithInfrared<'j> = &'j mut dyn for<'s> FnMut(Infrared<'s, 'j>) -> Option<Doing<'s>>;
type WithNfc<'j> = &'j mut dyn for<'s> FnMut(Nfc<'s, 'j>) -> Option<Doing<'s>>;
type WithRfid<'j> = &'j mut dyn for<'s> FnMut(Rfid<'s, 'j>) -> Option<Doing<'s>>;
type WithIbutton<'j> = &'j mut dyn for<'s> FnMut(Ibutton<'s, 'j>) -> Option<Doing<'s>>;
pub type WithHeader<'j> = &'j mut dyn for<'s> FnMut(Header<'s, 'j>) -> Option<Doing<'s>>;

enum With<'j> {
    Infrared(WithInfrared<'j>),
    Nfc(Role, WithNfc<'j>),
    Rfid(WithRfid<'j>),
    Ibutton(WithIbutton<'j>),
    Header(Which, WithHeader<'j>),
}

impl With<'_> {
    fn name(&self) -> Name {
        match self {
            Self::Infrared(_) => Name::of::<InfraredDriver>(),
            Self::Nfc(Role::Reader, _) => Name::of::<NfcReader>(),
            Self::Nfc(Role::Card, _) => Name::of::<NfcCard>(),
            Self::Rfid(_) => Name::of::<CoilDriver>(),
            Self::Ibutton(_) => Name::of::<ContactDriver>(),
            Self::Header(Which::Wires, _) => Name::of::<ChipsDriver>(),
            Self::Header(Which::Ear, _) => Name::of::<SerialDriver>(),
            Self::Header(Which::Reader, _) => Name::of::<DoorDriver>(),
        }
    }
}

struct InfraredDriver;
piece!(InfraredDriver, "infrared.piece", owns "firmware/src/platform/sets/infrared.rs");

// SAFETY: all that it takes of the bench and of the header goes back when it ends, and that is before its code goes. What the
// interrupts of its DMA run is in the firmware.
unsafe impl Piece for InfraredDriver {
    type Job<'j> = (Sets, &'j Stop, WithInfrared<'j>);
    type Done = Done;

    async fn perform((sets, stop, does): Self::Job<'_>) -> Done {
        infrared::drive(sets, stop, does).await
    }
}

struct NfcReader;
piece!(NfcReader, "nfc.piece", owns "firmware/src/platform/sets/nfc.rs");

// SAFETY: as above, and what its interrupts run is taken out of their places before that.
unsafe impl Piece for NfcReader {
    type Job<'j> = (Sets, &'j Stop, WithNfc<'j>);
    type Done = Done;

    async fn perform((sets, stop, does): Self::Job<'_>) -> Done {
        nfc::drive(sets, stop, does).await
    }
}

struct NfcCard;
piece!(NfcCard, "nfc-card.piece", owns "firmware/src/platform/sets/nfc_card.rs");

// SAFETY: as above.
unsafe impl Piece for NfcCard {
    type Job<'j> = (Sets, &'j Stop, WithNfc<'j>);
    type Done = Done;

    async fn perform((sets, stop, does): Self::Job<'_>) -> Done {
        nfc_card::drive(sets, stop, does).await
    }
}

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
    type Job<'j> = (Sets, &'j Stop, WithHeader<'j>);
    type Done = Done;

    async fn perform((.., does): Self::Job<'_>) -> Done {
        chips::drive(does).await
    }
}

struct SerialDriver;
piece!(SerialDriver, "serial.piece", owns "firmware/src/platform/sets/serial.rs");

// SAFETY: as above.
unsafe impl Piece for SerialDriver {
    type Job<'j> = (Sets, &'j Stop, WithHeader<'j>);
    type Done = Done;

    async fn perform((.., does): Self::Job<'_>) -> Done {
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
    type Job<'j> = (Sets, &'j Stop, WithHeader<'j>);
    type Done = Done;

    async fn perform((sets, stop, does): Self::Job<'_>) -> Done {
        door::drive(sets, stop, does).await
    }
}

/// Takes memory beside what is open. Code that nobody uses goes when there is no room with it.
pub fn find_room<T>(shelves: &Shelves, take: impl Fn() -> Option<T>) -> Option<T> {
    take().or_else(|| {
        shelves.0.forget_codes();
        take()
    })
}

impl Sets {
    /// Each of these gives its set to `does`. It is there until the end of what that begins.
    pub fn infrared<'j>(&'j self, stop: &'j Stop, does: WithInfrared<'j>) -> impl Future<Output = Done> + 'j {
        self.set(stop, With::Infrared(does))
    }

    pub fn nfc<'j>(&'j self, role: Role, stop: &'j Stop, does: WithNfc<'j>) -> impl Future<Output = Done> + 'j {
        self.set(stop, With::Nfc(role, does))
    }

    pub fn rfid<'j>(&'j self, stop: &'j Stop, does: WithRfid<'j>) -> impl Future<Output = Done> + 'j {
        self.set(stop, With::Rfid(does))
    }

    pub fn ibutton<'j>(&'j self, stop: &'j Stop, does: WithIbutton<'j>) -> impl Future<Output = Done> + 'j {
        self.set(stop, With::Ibutton(does))
    }

    pub fn header<'j>(&'j self, which: Which, stop: &'j Stop, does: WithHeader<'j>) -> impl Future<Output = Done> + 'j {
        self.set(stop, With::Header(which, does))
    }

    /// One wait for all of them, so the flash has it once.
    async fn set<'j>(&'j self, stop: &'j Stop, with: With<'j>) -> Done {
        let (name, mut with) = (with.name(), Some(with));
        let begin = &mut |code: Brought| {
            Some(match with.take()? {
                With::Infrared(does) => code.of::<InfraredDriver>()?.perform((*self, stop, does)),
                With::Nfc(Role::Reader, does) => code.of::<NfcReader>()?.perform((*self, stop, does)),
                With::Nfc(Role::Card, does) => code.of::<NfcCard>()?.perform((*self, stop, does)),
                With::Rfid(does) => code.of::<CoilDriver>()?.perform((*self, stop, does)),
                With::Ibutton(does) => code.of::<ContactDriver>()?.perform((*self, stop, does)),
                With::Header(Which::Wires, does) => code.of::<ChipsDriver>()?.perform((*self, stop, does)),
                With::Header(Which::Ear, does) => code.of::<SerialDriver>()?.perform((*self, stop, does)),
                With::Header(Which::Reader, does) => code.of::<DoorDriver>()?.perform((*self, stop, does)),
            })
        };
        self.bring(name, stop, begin).await
    }

    /// The bench, for a set that needs it. It is one thing of the firmware, so that no two pieces have the code of it.
    async fn bench(&self, stop: &Stop) -> Result<Turn<'static, Bench>, Lacks> {
        stop.race(|| self.shared.bench.take()).await.map_err(|_| Lacks::Turn)
    }

    /// Does this job with the code of the piece.
    pub async fn run<P: Piece<Done = Done>>(&self, stop: &Stop, job: P::Job<'_>) -> Done {
        let mut job = Some(job);
        let begin = &mut |code: Brought| {
            // SAFETY: `bring` gives the code of the name that it gets, which is the one of `P`.
            let code = unsafe { Loaded::<P>::known(code) };
            Some(code.perform(job.take()?))
        };
        self.bring(Name::of::<P>(), stop, begin).await
    }

    /// The code comes beside what is open. What nobody uses of that goes first when there is no room. It is the same for all
    /// of them, so the flash has it once.
    async fn bring<'j>(
        &self,
        name: Name,
        stop: &Stop,
        begin: &mut dyn FnMut(Brought) -> Option<Performs<'j, Done>>,
    ) -> Done {
        let brings = async || match bring(name, self.arena, self.keeper).await {
            Err(Refusal::NoRoom) => {
                self.shelves.0.forget_codes();
                bring(name, self.arena, self.keeper).await
            }
            brought => brought,
        };
        let code = stop.race(brings).await.map_err(|_| Lacks::Turn)?;
        let code = code.map_err(|why| if why == Refusal::NoRoom { Lacks::Room } else { Lacks::Code(why) })?;
        begin(code).ok_or(Lacks::Room)?.await
    }

    /// Memory that the DMA goes round in.
    pub fn rings<const PLACES: usize>(&self) -> Option<Space<PLACES>> {
        let mut block = self.shelves.0.block_now(Layout::new::<Both<PLACES>>())?;
        block.bytes().fill(0);
        Some(Space(block, PhantomData))
    }

    /// What the speaker plays from while a radio is heard.
    pub fn samples(&self) -> Option<Samples> {
        let mut block = self.shelves.0.block_now(Layout::new::<Sound>())?;
        block.bytes().fill(0);
        Some(Samples(block, PhantomData))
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

type Sound = [AtomicU16; PLACES];

/// It says what is in the block, also to `cargo budget --arena`.
pub struct Samples(Block<'static>, PhantomData<Sound>);

impl Samples {
    pub fn places(&mut self) -> &[AtomicU16] {
        // SAFETY: the block has the size and the alignment of them, every bit in it is one that they can have, and nobody else
        // has it. Whoever plays from it stops the DMA before this is free again.
        unsafe { self.0.start().cast::<Sound>().as_ref() }
    }
}

pub type Both<const PLACES: usize> = [[AtomicU32; PLACES]; 2];

pub struct Space<const PLACES: usize>(Block<'static>, PhantomData<Both<PLACES>>);

impl<const PLACES: usize> Space<PLACES> {
    pub fn rings(&mut self) -> Rings<'_> {
        // SAFETY: whoever has them here is dropped with its future, and the turn with the bench, which stops the DMA, ends
        // before the block goes back.
        unsafe { Rings::lent(self.lend()) }
    }

    /// For who gives them out anew for each turn with the bench.
    ///
    /// # Safety
    /// Whoever gets this is dropped before this is, with each turn that it gave them to.
    pub unsafe fn lend(&mut self) -> &'static mut Both<PLACES> {
        // SAFETY: the block has the size and the alignment of them, every bit in it is one that they can have, and nobody else
        // has it. The caller sees to the rest.
        unsafe { self.0.start().cast().as_mut() }
    }
}
