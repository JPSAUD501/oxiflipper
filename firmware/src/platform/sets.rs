// SPDX-License-Identifier: GPL-3.0-only

//! The drivers of a radio, put together for one work of a screen or for one command of the cable.
//!
//! What is done with them comes as a `dyn`, so each set is in the firmware once, whoever asks. What they need beside the
//! bench is in the arena for as long, such as the rings of the DMA.

use core::{alloc::Layout, cell::Cell, marker::PhantomData, sync::atomic::AtomicU32};

use embassy_futures::select::{Either, select};
use oxiflipper_area_infrared::Light;
use oxiflipper_firmware_modules::{Antenna as Near, KeyPins as Contacts};
use oxiflipper_ports::{Coil, Ear as Hears, Emitter, Pins, Pool, Power, Stop};
use oxiflipper_ui::Ending;

use crate::{
    arena::{Arena, Block},
    loader::Doing,
    ports::{
        antenna::Antenna,
        coil::{self, RfidCoil},
        contact::IButton,
        ear::InfraredEar,
        emitter::{InfraredLight, Lamp, ModulePin},
        key_pins::KeyPins,
        near,
        pins::Kept,
        power::Given,
    },
    rooms::Shelves,
    shared::Shared,
    signals::{Dma, Ear, Lane, Rings, ibutton::Wire},
};

/// How many places the [`Rings`] of a receiver have. A signal of infrared with the shortest pulses, which are of 50 us,
/// takes 25 ms to fill them, a key that talks by itself 30 ms, and the pauses of a reader of ISO15693 10 ms.
pub const SHORT: usize = 512;
/// A card of 125 kHz that turns the phase of the field asks for the most: one for each 16 us.
const LONG: usize = 1024;

/// Where all of it comes from.
#[derive(Clone, Copy)]
pub struct Sets {
    pub shared: &'static Shared,
    pub shelves: &'static Shelves,
    pub arena: &'static Arena,
    pub random: &'static Pool,
}

/// Why nothing was done.
pub enum Lacks {
    Room,
    /// Who waited for the bench does not want it any more.
    Turn,
    /// Somebody else needed a pin of the header.
    Pin,
}

/// What each of them has. Whoever gets it also has things of its own, which are there for longer than the set.
pub struct Infrared<'s, 'j> {
    pub ear: &'s mut dyn Hears,
    pub emitter: &'s mut dyn Emitter,
    /// The emitter looks at it each time that it starts.
    pub light: &'s Cell<Light>,
    pub power: &'s mut dyn Power,
    pub pins: &'s mut dyn Pins,
    longer: PhantomData<&'s &'j ()>,
}

pub struct Rfid<'s, 'j> {
    pub coil: &'s mut dyn Coil,
    longer: PhantomData<&'s &'j ()>,
}

pub struct Ibutton<'s, 'j> {
    pub contact: &'s mut dyn Contacts,
    pub power: &'s mut dyn Power,
    longer: PhantomData<&'s &'j ()>,
}

pub struct Nfc<'s, 'j> {
    pub antenna: &'s mut dyn Near,
    longer: PhantomData<&'s &'j ()>,
}

/// The two channels that every radio but Sub-GHz has, with their rings.
macro_rules! dma {
    ($bench:expr, $space:expr) => {
        Dma { first: $bench.dma2_channel_1.reborrow(), second: $bench.dma2_channel_2.reborrow(), rings: $space.rings() }
    };
}

impl Sets {
    /// Memory that the DMA goes round in.
    pub fn rings<const PLACES: usize>(&self) -> Option<Space<PLACES>> {
        let mut block = self.shelves.0.block_now(Layout::new::<Both<PLACES>>())?;
        block.bytes().fill(0);
        Some(Space(block))
    }

    /// Each of these gives its set to `does`, which begins something with it, or gives nothing when that has no memory. The
    /// set is there until the end of it.
    pub async fn infrared<'j>(
        &self,
        stop: &Stop,
        does: &mut dyn for<'s> FnMut(Infrared<'s, 'j>) -> Option<Doing<'s>>,
    ) -> Result<Ending, Lacks> {
        let mut space = self.rings::<SHORT>().ok_or(Lacks::Room)?;
        let mut bench = stop.race(|| self.shared.bench.take()).await.map_err(|_| Lacks::Turn)?;
        let bench = &mut *bench;
        let lane = Lane::new(dma!(bench, space));
        let light = Cell::new(Light::Inside);
        let lamp = || match light.get() {
            Light::Inside => Lamp::Inside,
            Light::Module => Lamp::Module,
        };
        let kept = Kept::new("Infrared", None);
        let mut power = Given::to_person(self.shared);
        let mut ear = InfraredEar::new(bench.timer_2.reborrow(), bench.infrared_in.reborrow(), &lane);
        let (inside, pin) = (&mut bench.infrared_out, ModulePin::Kept(&kept));
        let mut emitter = InfraredLight::new(bench.timer_1.reborrow(), inside, pin, &lane, &lamp);
        let mut pins = &kept;
        let does = does(Infrared {
            ear: &mut ear,
            emitter: &mut emitter,
            light: &light,
            power: &mut power,
            pins: &mut pins,
            longer: PhantomData,
        });
        match select(does.ok_or(Lacks::Room)?, kept.keep()).await {
            Either::First(ending) => Ok(ending),
            Either::Second(()) => Err(Lacks::Pin),
        }
    }

    pub async fn rfid<'j>(
        &self,
        stop: &Stop,
        does: &mut dyn for<'s> FnMut(Rfid<'s, 'j>) -> Option<Doing<'s>>,
    ) -> Result<Ending, Lacks> {
        let mut space = self.rings::<LONG>().ok_or(Lacks::Room)?;
        let mut bench = stop.race(|| self.shared.bench.take()).await.map_err(|_| Lacks::Turn)?;
        let bench = &mut *bench;
        let lane = Lane::new(dma!(bench, space));
        let parts = coil::Parts {
            timer_1: bench.timer_1.reborrow(),
            timer_2: bench.timer_2.reborrow(),
            out: &mut bench.rfid_out,
            pull: bench.nfc_or_rfid.reborrow(),
            contact: bench.ibutton.reborrow(),
            clock: bench.rfid_carrier.reborrow(),
            comparator: bench.rfid_comparator.reborrow(),
            input: bench.rfid_in.reborrow(),
        };
        let mut coil = RfidCoil::new(parts, &lane);
        let does = does(Rfid { coil: &mut coil, longer: PhantomData }).ok_or(Lacks::Room)?;
        Ok(does.await)
    }

    pub async fn ibutton<'j>(
        &self,
        stop: &Stop,
        does: &mut dyn for<'s> FnMut(Ibutton<'s, 'j>) -> Option<Doing<'s>>,
    ) -> Result<Ending, Lacks> {
        let mut space = self.rings::<SHORT>().ok_or(Lacks::Room)?;
        let mut bench = stop.race(|| self.shared.bench.take()).await.map_err(|_| Lacks::Turn)?;
        let bench = &mut *bench;
        let ear = Ear {
            timer: bench.timer_2.reborrow(),
            dma: dma!(bench, space),
            comparator: bench.rfid_comparator.reborrow(),
            pin: bench.rfid_in.reborrow(),
        };
        let wire = Wire {
            contact: bench.ibutton.reborrow(),
            line: bench.line_14.reborrow(),
            edge: &mut bench.line_14_interrupt,
            timer: bench.timer_1.reborrow(),
            alarm: &mut bench.timer_1_round,
            pull: bench.nfc_or_rfid.reborrow(),
        };
        let mut contact = KeyPins::new(IButton::new(wire, ear), self.arena).ok_or(Lacks::Room)?;
        let mut power = Given::to_person(self.shared);
        let does = does(Ibutton { contact: &mut contact, power: &mut power, longer: PhantomData });
        Ok(does.ok_or(Lacks::Room)?.await)
    }

    pub async fn nfc<'j>(
        &self,
        stop: &Stop,
        does: &mut dyn for<'s> FnMut(Nfc<'s, 'j>) -> Option<Doing<'s>>,
    ) -> Result<Ending, Lacks> {
        let mut space = self.rings::<SHORT>().ok_or(Lacks::Room)?;
        let mut bench = stop.race(|| self.shared.bench.take()).await.map_err(|_| Lacks::Turn)?;
        let parts = near::Parts::new(&mut bench, space.rings(), self.random);
        let mut antenna = Antenna::new(parts, self.arena).ok_or(Lacks::Room)?;
        let does = does(Nfc { antenna: &mut antenna, longer: PhantomData }).ok_or(Lacks::Room)?;
        Ok(does.await)
    }
}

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
