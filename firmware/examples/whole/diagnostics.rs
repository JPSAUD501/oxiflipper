// SPDX-License-Identifier: GPL-3.0-only

//! As `src/jobs/diagnostics.rs`, with the code of the area on the card.

use core::{convert::Infallible, future::pending};

use embassy_futures::select::{Either, select};
use oxiflipper_app::Tell;
use oxiflipper_area_diagnostics::{Diagnostics, Held, What, Work, job::refuse};
use oxiflipper_firmware_modules::{DiagnosticsPorts as Ports, Job};
use oxiflipper_header::Pin;
use oxiflipper_ports::{
    Card, Stop, Stopped,
    bench::{Field, Refused, Subghz, Wave},
};
use oxiflipper_ui::{Ending, Permit};

use crate::{
    handed,
    header::owner::{self, Ask, Loan, Parts},
    people::World,
    ports::{
        bench::{
            NAME, Nothing,
            air::{self, Radio},
            bluetooth,
            body::Parts as Body,
            cable::Port,
            coil::{Rfid, Switch},
            inside::Within,
            take,
        },
        clock::Ticking,
        ear::InfraredEar,
        emitter::{InfraredLight, Lamp, ModulePin},
        radio::{
            half::{Half, Side},
            wire::{DataWire, Outlets},
        },
    },
    power,
    radios::{
        nfc,
        outside::{Select, Socket, open},
        spi::Wires,
        subghz::{self, Data},
    },
    shared::Speaker,
    signals::{Comparator, Dma, Lane, Rings},
    slips::Telling,
    speaker::Tones,
    works::{Doing, EDGES, NO_ROOM, dma, rings, wires},
};

pub async fn work(doing: Doing<'_, Diagnostics>, card: &dyn Card) -> Ending {
    let Doing { part, work, held, permit, stop, change, telling, world } = doing;
    let Some(mut rings) = rings::<EDGES>(world.arena) else { return NO_ROOM };
    let inside = Within::new(world.arena, world.roles);
    let test = Test { part, work, change, permit, world, inside: &inside, card, stop, telling };
    // How the module is wired is in the options of another area, which an order does not say yet.
    match test.run(&mut rings, handed(), held).await {
        Ok(ending) => ending,
        Err(End::Stopped) => Ending::Stopped,
        Err(End::Refused(why)) => Ending::Failed(refuse(why, &inside, &Tell::new(telling)).await),
    }
}

/// Why it ended without being done.
enum End {
    /// The person did not wait for a part.
    Stopped,
    /// A part is not to be had, which nobody was told yet.
    Refused(Refused),
}

impl From<Refused> for End {
    fn from(why: Refused) -> Self {
        Self::Refused(why)
    }
}

impl From<Stopped> for End {
    fn from(Stopped: Stopped) -> Self {
        Self::Stopped
    }
}

struct Test<'t> {
    part: u8,
    work: &'t Work,
    change: &'t dyn Fn() -> Option<Work>,
    permit: Option<&'t Permit>,
    world: &'static World,
    inside: &'t Within,
    card: &'t dyn Card,
    stop: &'t Stop,
    telling: &'t Telling<'t, Diagnostics>,
}

impl Test<'_> {
    async fn run(&self, rings: &mut Rings<'static>, select: Select, held: &mut Held) -> Result<Ending, End> {
        let World { shared, users, plug, reader, .. } = *self.world;
        let idle = &mut Idle::default();
        match &self.work.what {
            What::Memory
            | What::Tasks
            | What::Health
            | What::Log { .. }
            | What::LogPins
            | What::Stack
            | What::Pictures
            | What::Timings(_)
            | What::Keys(_) => self.go(idle.ports(self), held, pending()).await,
            What::Power => self.go(idle.ports(self), held, self.inside.look_at_power()).await,
            What::Registers => {
                self.stop.race(|| self.inside.read_registers(&shared.bus)).await?;
                self.go(idle.ports(self), held, self.inside.keep_reading(&shared.bus)).await
            }
            What::Lamp(_) | What::Panel(_) => {
                self.go(Ports { body: &mut Body::default(), ..idle.ports(self) }, held, pending()).await
            }
            What::Shake => {
                let mut motor = self.stop.race(|| take(&shared.motor)).await??;
                self.go(Ports { body: &mut Body::motor(&mut motor), ..idle.ports(self) }, held, pending()).await
            }
            What::Play { .. } => {
                let mut speaker = self.stop.race(|| take(&shared.speaker)).await??;
                let Speaker { timer, pin, .. } = &mut *speaker;
                let mut pin = pin.lend();
                let tones = Tones::new(timer.reborrow(), pin.pin());
                self.go(Ports { body: &mut Body::speaker(tones), ..idle.ports(self) }, held, pending()).await
            }
            What::Cable | What::Usb(_) => {
                self.go(Ports { cable: &mut Port::new(users, plug), ..idle.ports(self) }, held, pending()).await
            }
            What::Card { .. } => {
                let (cable, reader) = (&mut Port::new(users, plug), &mut reader.port(users));
                self.go(Ports { cable, reader, ..idle.ports(self) }, held, pending()).await
            }
            What::Signals => self.signals(rings, idle, held).await,
            What::Bursts => self.bursts(rings, idle, held).await,
            What::Listen(wave) | What::Send(wave) => match wave {
                Wave::Subghz { radio: Subghz::Inside(_), .. } => self.radio_inside(rings, idle, held).await,
                Wave::Subghz { radio: Subghz::Outside, .. } => self.radio_outside(rings, select, idle, held).await,
                Wave::Bluetooth { .. } => self.bluetooth(idle, held).await,
            },
            What::Hop { .. } => self.bluetooth(idle, held).await,
            What::Field(field) => self.field(*field, idle, held).await,
        }
    }

    /// The job itself, with what goes on beside it.
    async fn go<'j>(
        &'j self,
        ports: Ports<'j>,
        held: &'j mut Held,
        beside: impl Future<Output = Infallible>,
    ) -> Result<Ending, End> {
        let Self { part, work, change, permit, stop, telling, world, .. } = *self;
        let tell = Tell::new(telling);
        let Some(does) =
            world.shelves.begin::<Diagnostics>(part, Job { work, ports, held, permit, stop, change, tell })
        else {
            return Ok(NO_ROOM);
        };
        match select(does, beside).await {
            Either::First(ending) => Ok(ending),
            Either::Second(never) => match never {},
        }
    }

    /// The same with pins of the header, which another job can take from it.
    async fn go_on_pins<'j>(
        &'j self,
        ports: Ports<'j>,
        held: &'j mut Held,
        pins: &Loan,
        parts: Parts,
    ) -> Result<Ending, End> {
        match select(self.go(ports, held, pending()), pins.lost()).await {
            Either::First(done) => done,
            Either::Second(_) => Err(Refused::Busy(owner::user(parts).unwrap_or_default()).into()),
        }
    }

    async fn pins(&self, parts: Parts) -> Result<Loan, End> {
        let wish = Ask::new(NAME, parts).lend().map_err(|taken| Refused::Busy(taken.by))?;
        let loan = self.stop.race(|| wish).await?;
        Ok(loan.map_err(|_| Refused::Busy(owner::user(parts).unwrap_or_default()))?)
    }

    async fn signals(&self, rings: &mut Rings<'static>, idle: &mut Idle, held: &mut Held) -> Result<Ending, End> {
        let mut bench = self.stop.race(|| take(&self.world.shared.bench)).await??;
        let bench = &mut *bench;
        let lane = Lane::new(dma!(bench, rings));
        let mut ear = InfraredEar::new(bench.timer_2.reborrow(), bench.infrared_in.reborrow(), &lane);
        self.go(Ports { ear: &mut ear, ..idle.ports(self) }, held, pending()).await
    }

    async fn bursts(&self, rings: &mut Rings<'static>, idle: &mut Idle, held: &mut Held) -> Result<Ending, End> {
        let mut bench = self.stop.race(|| take(&self.world.shared.bench)).await??;
        let bench = &mut *bench;
        let parts = Parts::pin(Pin::A7);
        let loan = self.pins(parts).await?;
        let lane = Lane::new(dma!(bench, rings));
        let lamp = || Lamp::Module;
        let mut light =
            InfraredLight::new(bench.timer_1.reborrow(), &mut bench.infrared_out, ModulePin::Loan(&loan), &lane, &lamp);
        self.go_on_pins(Ports { pin: &mut light, ..idle.ports(self) }, held, &loan, parts).await
    }

    async fn radio_inside(&self, rings: &mut Rings<'static>, idle: &mut Idle, held: &mut Held) -> Result<Ending, End> {
        let World { shared, country, .. } = *self.world;
        let law = country.law();
        let mut bench = self.stop.race(|| take(&shared.bench)).await??;
        let bench = &mut *bench;
        // The charger makes noise.
        let _no_charging = power::pause_charging();
        let wires = wires!(bench);
        let mut radio = subghz::inside(wires.for_subghz(), &mut bench.subghz_select, &mut bench.subghz_antenna);
        // Whether the wire of the signal follows the chip shows only here, and no signal ever comes when it does not.
        radio.check(&mut Data::new(bench.subghz_data.reborrow())).map_err(air::refused)?;
        let lane = Lane::new(dma!(bench, rings));
        let outlets = Outlets::default();
        let wire = DataWire::new(bench.timer_2.reborrow(), bench.subghz_data.reborrow(), &lane, &outlets);
        let mut half = Half::new("inside", radio, wire, law);
        self.go(Ports { air: &mut Radio::new(&mut half, law), ..idle.ports(self) }, held, pending()).await
    }

    async fn radio_outside(
        &self,
        rings: &mut Rings<'static>,
        select: Select,
        idle: &mut Idle,
        held: &mut Held,
    ) -> Result<Ending, End> {
        let World { shared, country, .. } = *self.world;
        let law = country.law();
        let mut bench = self.stop.race(|| take(&shared.bench)).await??;
        let bench = &mut *bench;
        let mut supply = self.stop.race(|| take(&shared.supply)).await??;
        let loan = self.pins(select.pins()).await?;
        let mut pins = Socket::of(&loan, select).map_err(|_| Refused::Failed)?;

        let wires = wires!(bench);
        // Both are on the same bus, so the one inside has to hold still.
        let (_inside, bus) = wires.for_both(pins.bus.wires());
        let opened = self.stop.race(|| open(bus, &mut pins.select, pins.data.pin(), &mut supply)).await?;
        let (radio, is_there) = opened;
        is_there.map_err(air::no_module)?;
        let comparator = Comparator::on_header(bench.rfid_comparator.reborrow()).await;
        let lane = Lane::new(dma!(bench, rings));
        let (outside, outlets) = ((pins.data.pin(), &comparator), Outlets::default());
        let (timer, inside) = (bench.timer_2.reborrow(), bench.subghz_data.reborrow());
        let (_, wire) = DataWire::both(timer, inside, outside, &lane, &outlets);
        let mut half = Half::new("outside", radio, wire, law);
        let half: &mut dyn Side = &mut half;
        self.go_on_pins(Ports { air: &mut Radio::new(half, law), ..idle.ports(self) }, held, &loan, select.pins()).await
    }

    async fn bluetooth(&self, idle: &mut Idle, held: &mut Held) -> Result<Ending, End> {
        let roles = self.world.roles;
        let hold = self.stop.race(|| bluetooth::take(roles)).await??;
        let radio = bluetooth::Radio::new();
        self.go(Ports { air: &mut &radio, ..idle.ports(self) }, held, radio.tend(&hold, roles.bluetooth())).await
    }

    async fn field(&self, field: Field, idle: &mut Idle, held: &mut Held) -> Result<Ending, End> {
        let mut bench = self.stop.race(|| take(&self.world.shared.bench)).await??;
        let bench = &mut *bench;
        let switch = Switch::new();
        let ports = Ports { coil: &mut &switch, ..idle.ports(self) };
        if let Field::Rfid { .. } = field {
            let parts = Rfid {
                timer: bench.timer_1.reborrow(),
                out: &mut bench.rfid_out,
                pull: bench.nfc_or_rfid.reborrow(),
                contact: bench.ibutton.reborrow(),
            };
            return self.go(ports, held, switch.rfid(parts)).await;
        }
        let chip = nfc::nfc(
            nfc::Parts {
                wires: wires!(bench),
                select: &mut bench.nfc_select,
                interrupt: bench.nfc_or_rfid.reborrow(),
                line: bench.line_2.reborrow(),
                line_interrupt: &mut bench.line_2_interrupt,
            },
            nfc::Clock::new(),
        );
        self.go(ports, held, switch.nfc(chip)).await
    }
}

/// One for each port that a work does not use.
struct Idle {
    body: Nothing,
    air: Nothing,
    coil: Nothing,
    cable: Nothing,
    reader: Nothing,
    ear: Nothing,
    pin: Nothing,
}

impl Default for Idle {
    fn default() -> Self {
        Self { body: Nothing, air: Nothing, coil: Nothing, cable: Nothing, reader: Nothing, ear: Nothing, pin: Nothing }
    }
}

impl Idle {
    fn ports<'p>(&'p mut self, test: &'p Test<'_>) -> Ports<'p> {
        Ports {
            clock: &Ticking,
            inside: test.inside,
            card: test.card,
            body: &mut self.body,
            air: &mut self.air,
            coil: &mut self.coil,
            cable: &mut self.cable,
            reader: &mut self.reader,
            ear: &mut self.ear,
            pin: &mut self.pin,
        }
    }
}
