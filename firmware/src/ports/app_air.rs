// SPDX-License-Identifier: GPL-3.0-only

//! The infrared light and the radio for an app from the card. What the app does with them is in `crates/app-air`, and this
//! is the hardware that it gets for that: only while nobody else has it, and until anybody else asks.

use core::{
    future::Future,
    pin::{self, pin},
};

use embassy_futures::select::{Either, Either3, select, select3};
use embassy_time::{Duration, Instant, Timer};
use oxiflipper_app_air::{Air, Opens, Parts, Rules, Vault};
use oxiflipper_cc1101::Law;
use oxiflipper_header::Pin;
use oxiflipper_kit::{By, Missing, Refusal};
use oxiflipper_ports::{Antenna, Barred, Ear, Emitter, Limits, Region};

use super::{
    ear::InfraredEar,
    emitter::{InfraredLight, Lamp},
    radio::{
        SubGhz,
        half::{Half, Side},
        wire::{DataWire, Outlets},
    },
};
use crate::{
    bench::Bench,
    header::owner::{self, Ask, Loan},
    power,
    radios::{
        outside::{Select, Socket, open},
        spi::Wires,
        subghz::inside,
    },
    second_core::Fault,
    secrets::{Block, Cipher, Direction, Slot},
    shared::{Shared, Supply},
    signals::{Comparator, Dma, Lane, Rings, infrared},
    turns::Turn,
};

const OTHER: Refusal = Refusal::InUse(By::Other);
/// How long to wait for whoever lets go of a pin. It does so at once, so one that does not is stuck. With the 5 V it takes
/// as long as the charger does, which gives up before this.
const PATIENCE: Duration = Duration::from_secs(3);

/// What the person chose in the settings of the device, which can change at any time.
#[derive(Clone, Copy)]
pub struct Choices {
    pub antenna: Antenna,
    /// How the radio on top is wired.
    pub module: Select,
    /// With [`Lamp::Module`] the one on top is used when it is there, and the one inside when not.
    pub lamp: Lamp,
    pub limits: Limits,
}

/// The hardware for the apps, and what the device may do with it. There is one, because the memory of the signals is not
/// shared.
pub struct ForApps<'a> {
    /// What a person reads who wants a pin that the app has.
    name: &'a str,
    shared: &'static Shared,
    rings: Rings<'a>,
    law: &'a Law,
    choices: &'a dyn Fn() -> Choices,
}

/// The same law, for what the app only asks about.
pub struct Asked<'a> {
    pub law: &'a Law,
    pub choices: &'a dyn Fn() -> Choices,
}

impl Rules for Asked<'_> {
    fn limits(&self) -> Limits {
        (self.choices)().limits
    }

    fn may_send(&self, hertz: u32) -> Result<(), Barred> {
        self.law.may_send(hertz, self.limits())
    }

    fn region(&self) -> Option<Region> {
        self.law.region().map(Into::into)
    }
}

impl<'a> ForApps<'a> {
    pub const fn new(
        name: &'a str,
        shared: &'static Shared,
        rings: Rings<'a>,
        law: &'a Law,
        choices: &'a dyn Fn() -> Choices,
    ) -> Self {
        Self { name, shared, rings, law, choices }
    }

    async fn borrow(&self, ask: Ask) -> Result<Loan, Refusal> {
        let wish = ask.lend().map_err(|_| OTHER)?;
        match select(wish, Timer::after(PATIENCE)).await {
            Either::First(Ok(loan)) => Ok(loan),
            _ => Err(OTHER),
        }
    }

    /// All that the module on top is on.
    async fn header(&self, select: Select) -> Result<(Loan, Turn<'static, Supply>), Refusal> {
        let loan = self.borrow(Ask::new(self.name, select.pins())).await?;
        Ok((loan, self.shared.supply.try_take().ok_or(OTHER)?))
    }

    async fn with_light(
        &mut self,
        bench: &mut Bench,
        lamp: Option<&Loan>,
        work: impl AsyncFnOnce(&mut dyn Ear, &mut dyn Emitter),
    ) -> Result<(), Refusal> {
        let mut pin = lamp.map(|loan| loan.lend().map_err(|_| OTHER)).transpose()?;
        let has_module = match &mut pin {
            Some(pin) => infrared::has_module(pin.pin()).await,
            None => false,
        };
        let lane = Lane::new(Dma {
            first: bench.dma2_channel_1.reborrow(),
            second: bench.dma2_channel_2.reborrow(),
            rings: self.rings.reborrow(),
        });
        let mut ear = InfraredEar::new(bench.timer_2.reborrow(), bench.infrared_in.reborrow(), &lane);
        let lamp = || if has_module { Lamp::Module } else { Lamp::Inside };
        let module = pin.as_mut().map(|pin| pin.pin());
        let timer = bench.timer_1.reborrow();
        let mut light = InfraredLight::new(timer, &mut bench.infrared_out, module, &lane, &lamp);
        work(&mut ear, &mut light).await;
        Ok(())
    }

    async fn with_radio(
        &mut self,
        bench: &mut Bench,
        header: Option<(&Loan, &mut Supply)>,
        select: Select,
        work: impl AsyncFnOnce(&mut dyn Air),
    ) -> Result<(), Refusal> {
        let law = self.law;
        let wires = Wires {
            spi: bench.spi.reborrow(),
            clock: bench.spi_clock.reborrow(),
            input: bench.spi_in.reborrow(),
            output: bench.spi_out.reborrow(),
        };
        let lane = Lane::new(Dma {
            first: bench.dma2_channel_1.reborrow(),
            second: bench.dma2_channel_2.reborrow(),
            rings: self.rings.reborrow(),
        });
        let (timer, data) = (bench.timer_2.reborrow(), bench.subghz_data.reborrow());
        let outlets = Outlets::default();
        let (chip, antenna) = (&mut bench.subghz_select, &mut bench.subghz_antenna);

        let Some((loan, supply)) = header else {
            let wire = DataWire::new(timer, data, &lane, &outlets);
            let mut inside = Half::new("inside", inside(wires.for_subghz(), chip, antenna), wire, law);
            work(&mut SubGhz::new(&mut inside, None, law)).await;
            return Ok(());
        };
        let mut pins = Socket::of(loan, select).map_err(|_| OTHER)?;
        let (bus, other_bus) = wires.for_both(pins.bus.wires());
        // Why there is none is for the page of the module. The app hears that it is missing.
        let (module, answer) = open(other_bus, &mut pins.select, pins.data.pin(), supply).await;
        let module = answer.is_ok().then_some(module);
        let comparator = Comparator::on_header(bench.rfid_comparator.reborrow()).await;
        let (wire, other_wire) = DataWire::both(timer, data, (pins.data.pin(), &comparator), &lane, &outlets);
        let mut inside = Half::new("inside", inside(bus, chip, antenna), wire, law);
        let mut outside = module.map(|module| Half::new("outside", module, other_wire, law));
        let outside = outside.as_mut().map(|half| half as &mut dyn Side);
        work(&mut SubGhz::new(&mut inside, outside, law)).await;
        Ok(())
    }
}

/// Ends the work where it is as soon as somebody else needs one of the two. The work stays where its caller has it, or
/// there would be room for it twice.
async fn until(
    wanted: impl Future<Output = ()>,
    loan: Option<&Loan>,
    work: pin::Pin<&mut impl Future<Output = Result<(), Refusal>>>,
) -> Result<(), Refusal> {
    let lost = async {
        match loan {
            Some(loan) => loan.lost().await,
            None => core::future::pending().await,
        }
    };
    match select3(wanted, lost, work).await {
        Either3::First(()) => Err(OTHER),
        // The 5 V are only for the module.
        Either3::Second(owner::Lost::NoPower(_)) => Err(Refusal::Missing(Missing::Radio)),
        Either3::Second(owner::Lost::TakenAway) => Err(OTHER),
        Either3::Third(done) => done,
    }
}

impl Parts for ForApps<'_> {
    async fn light(&mut self, work: impl AsyncFnOnce(&mut dyn Ear, &mut dyn Emitter)) -> Result<(), Refusal> {
        let mut turn = self.shared.bench.try_take().ok_or(OTHER)?;
        let wanted = self.shared.bench.wanted();
        let lamp = match (self.choices)().lamp {
            Lamp::Inside => None,
            Lamp::Module => self.borrow(Ask::new(self.name, owner::Parts::pin(Pin::A7)).fed()).await.ok(),
        };
        let work = pin!(self.with_light(&mut turn, lamp.as_ref(), work));
        until(wanted, lamp.as_ref(), work).await
    }

    async fn radio(&mut self, from: Antenna, work: impl AsyncFnOnce(&mut dyn Air)) -> Result<(), Refusal> {
        let mut turn = self.shared.bench.try_take().ok_or(OTHER)?;
        let wanted = self.shared.bench.wanted();
        // The charger is a source of noise for a radio.
        let _quiet = power::pause_charging();
        let select = (self.choices)().module;
        let mut header = match from {
            Antenna::Inside => None,
            // Pins that somebody else has are no module.
            Antenna::Automatic => self.header(select).await.ok(),
            Antenna::Outside => Some(self.header(select).await?),
        };
        let (loan, supply) = header.as_mut().map(|(loan, supply)| (&*loan, &mut **supply)).unzip();
        let work = pin!(self.with_radio(&mut turn, loan.zip(supply), select, work));
        until(wanted, loan, work).await
    }

    fn chosen(&self) -> Antenna {
        (self.choices)().antenna
    }
}

/// The key that the lists of the makers are encrypted with, in the place where upstream has it too. Nobody can read it, and
/// what it opens stays in the memory of the firmware for as long as one signal takes.
pub struct MakersKey(pub &'static Shared);

/// The second core is off for a moment when the device starts and when Bluetooth changes its role.
const ON_WITHIN: Duration = Duration::from_secs(2);
const LOOK_EVERY: Duration = Duration::from_millis(20);

impl Vault for MakersKey {
    type Opened<'v> = BlockByBlock;

    async fn open(&self) -> Option<BlockByBlock> {
        let Self(shared) = self;
        let slot = Slot::new(1)?;
        let end = Instant::now() + ON_WITHIN;
        loop {
            match shared.secrets.open(&shared.second_core, slot, Direction::Decrypt, &[0; 16]).await {
                Ok(cipher) => return Some(BlockByBlock { cipher, before: [0; 16] }),
                Err(Fault::Off) if Instant::now() < end => Timer::after(LOOK_EVERY).await,
                Err(fault) => {
                    defmt::warn!("the keys of the makers are out of reach: {}", fault);
                    return None;
                }
            }
        }
    }
}

/// The chip mixes each block with the one before it, and the lists begin anew where they want. So that is taken out again.
pub struct BlockByBlock {
    cipher: Cipher<'static>,
    before: Block,
}

impl Opens for BlockByBlock {
    fn decrypt(&mut self, block: [u32; 4]) -> [u32; 4] {
        let mut bytes: Block = [0; 16];
        bytes.as_chunks_mut().0.iter_mut().zip(block).for_each(|(bytes, word)| *bytes = word.to_be_bytes());
        let mut opened = [bytes];
        self.cipher.go_on(&mut opened);
        let [opened] = opened;
        let mut words = [0; 4];
        let plain = opened.as_chunks().0.iter().zip(self.before.as_chunks().0);
        words
            .iter_mut()
            .zip(plain)
            .for_each(|(word, (new, old))| *word = u32::from_be_bytes(*new) ^ u32::from_be_bytes(*old));
        self.before = bytes;
        words
    }
}
