// SPDX-License-Identifier: GPL-3.0-only

//! As `src/jobs/diagnostics.rs`, with the code of the area on the card.

use core::{
    convert::Infallible,
    pin::{Pin as Pinned, pin},
    task::{Context, Poll},
};

use oxiflipper_app::Tell;
use oxiflipper_area_diagnostics::{Diagnostics, What, job::refuse};
use oxiflipper_firmware_modules::{DiagnosticsPorts as Ports, Errand, Lent, Line, Marked, Seen, Told};
use oxiflipper_header::Pin;
use oxiflipper_ports::{
    Card, Stop, Stopped,
    bench::{Field, Refused, Subghz, Wave},
};
use oxiflipper_ui::{Cases as _, Ending, Permit, oxi::ProblemCode, sort};

use crate::{
    bench::Bench,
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
    speaker::Tones,
    turns::{Rest, Turn, Turns},
    works::{Doing, EDGES, Going, NO_ROOM, dma, rings, wires},
};

pub async fn work(doing: Doing<'_>, card: &dyn Card) -> Ending {
    let Doing { part, errand: Errand { work: seen, held, permit, stop, line }, world } = doing;
    let Some(work) = Marked::look::<Diagnostics, sort::Work>(seen) else { return Ending::Failed(ProblemCode::Failed) };
    let Some(mut rings) = rings::<EDGES>(world.arena) else { return NO_ROOM };
    let inside = Within::new(world.arena, world.roles);
    let test = Test { part, what: &work.what, seen, permit, world, inside: &inside, card, stop, line };
    // How the module is wired is in the options of another area, which an order does not say yet.
    match test.run(&mut rings, handed(), held).await {
        Ok(ending) => ending,
        Err(End::Stopped) => Ending::Stopped,
        Err(End::Refused(why)) => {
            let told = Told::<Diagnostics>::new(line);
            Ending::Failed(refuse(why, &inside, &Tell::new(&told)).await)
        }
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
    what: &'t What,
    seen: Seen<'t>,
    permit: Option<&'t Permit>,
    world: &'static World,
    inside: &'t Within,
    card: &'t dyn Card,
    stop: &'t Stop,
    line: &'t dyn Line,
}

/// The job itself, and what goes on beside it or takes something away from it. There is one poll for whatever that is.
struct Goes<'j, 'b> {
    does: Going<'j>,
    beside: Option<Beside<'b>>,
}

type Beside<'b> = Pinned<&'b mut dyn Future<Output = End>>;

impl Future for Goes<'_, '_> {
    type Output = Result<Ending, End>;

    #[inline(never)]
    fn poll(mut self: Pinned<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        if let Poll::Ready(ending) = Pinned::new(&mut self.does).poll(cx) {
            return Poll::Ready(Ok(ending));
        }
        match &mut self.beside {
            Some(beside) => beside.as_mut().poll(cx).map(Err),
            None => Poll::Pending,
        }
    }
}

/// What is never over by itself.
async fn endless(work: impl Future<Output = Infallible>) -> End {
    match work.await {}
}

impl Test<'_> {
    async fn run(&self, rings: &mut Rings<'static>, select: Select, held: Lent<'_>) -> Result<Ending, End> {
        let World { shared, users, plug, reader, roles, .. } = *self.world;
        let idle = &mut Idle::default();
        match self.what {
            What::Memory
            | What::Tasks
            | What::Health
            | What::Log { .. }
            | What::LogPins
            | What::Stack
            | What::Pictures
            | What::Timings(_)
            | What::Keys(_) => self.go(idle.ports(self), held, None).await,
            What::Power => self.go(idle.ports(self), held, Some(pin!(endless(self.inside.look_at_power())))).await,
            What::Registers => {
                self.stop.race(|| self.inside.read_registers(&shared.bus)).await?;
                let reads = pin!(endless(self.inside.keep_reading(&shared.bus)));
                self.go(idle.ports(self), held, Some(reads)).await
            }
            What::Lamp(_) | What::Panel(_) => {
                self.go(Ports { body: &mut Body::default(), ..idle.ports(self) }, held, None).await
            }
            What::Shake => {
                let mut motor = self.take(&shared.motor).await?;
                self.go(Ports { body: &mut Body::motor(&mut motor), ..idle.ports(self) }, held, None).await
            }
            What::Play { .. } => {
                let mut speaker = self.take(&shared.speaker).await?;
                let Speaker { timer, pin, .. } = &mut *speaker;
                let mut pin = pin.lend();
                let tones = Tones::new(timer.reborrow(), pin.pin());
                self.go(Ports { body: &mut Body::speaker(tones), ..idle.ports(self) }, held, None).await
            }
            What::Cable | What::Usb(_) | What::Card { .. } => {
                let (cable, reader) = (&mut Port::new(users, plug), &mut reader.port(users));
                let mut ports = Ports { cable, ..idle.ports(self) };
                if let What::Card { .. } = self.what {
                    ports.reader = reader;
                }
                self.go(ports, held, None).await
            }
            What::Hop { .. } | What::Listen(Wave::Bluetooth { .. }) | What::Send(Wave::Bluetooth { .. }) => {
                let hold = self.stop.race(|| bluetooth::take(roles)).await??;
                let radio = bluetooth::Radio::new();
                let tends = pin!(endless(radio.tend(&hold, roles.bluetooth())));
                self.go(Ports { air: &mut &radio, ..idle.ports(self) }, held, Some(tends)).await
            }
            What::Signals | What::Bursts | What::Field(_) | What::Listen(_) | What::Send(_) => {
                let mut bench = self.take(&shared.bench).await?;
                self.on_bench(&mut bench, rings, select, idle, held).await
            }
        }
    }

    #[inline(never)]
    fn go<'j, 'b>(&'j self, ports: Ports<'j>, held: Lent<'j>, beside: Option<Beside<'b>>) -> Goes<'j, 'b> {
        let Self { part, seen: work, permit, stop, line, world, .. } = *self;
        let does = Going(world.shelves.begin::<Diagnostics>(part, Errand { work, held, permit, stop, line }, ports));
        Goes { does, beside }
    }

    async fn take<T: Rest>(&self, turns: &'static Turns<T>) -> Result<Turn<'static, T>, End> {
        Ok(self.stop.race(|| take(turns)).await??)
    }

    async fn pins(&self, parts: Parts) -> Result<Loan, End> {
        let wish = Ask::new(NAME, parts).lend().map_err(|taken| Refused::Busy(taken.by))?;
        let loan = self.stop.race(|| wish).await?;
        Ok(loan.map_err(|_| Refused::Busy(owner::user(parts).unwrap_or_default()))?)
    }

    /// What has one of the radios, or a pin that they have too.
    async fn on_bench(
        &self,
        bench: &mut Bench,
        rings: &mut Rings<'static>,
        select: Select,
        idle: &mut Idle,
        held: Lent<'_>,
    ) -> Result<Ending, End> {
        match self.what {
            What::Signals => {
                let lane = Lane::new(dma!(bench, rings));
                let mut ear = InfraredEar::new(bench.timer_2.reborrow(), bench.infrared_in.reborrow(), &lane);
                self.go(Ports { ear: &mut ear, ..idle.ports(self) }, held, None).await
            }
            What::Bursts => {
                let parts = Parts::pin(Pin::A7);
                let loan = self.pins(parts).await?;
                let lane = Lane::new(dma!(bench, rings));
                let lamp = || Lamp::Module;
                let (timer, pin) = (bench.timer_1.reborrow(), ModulePin::Loan(&loan));
                let mut light = InfraredLight::new(timer, &mut bench.infrared_out, pin, &lane, &lamp);
                let lost = pin!(lost(&loan, parts));
                self.go(Ports { pin: &mut light, ..idle.ports(self) }, held, Some(lost)).await
            }
            What::Field(field) => self.field(bench, *field, idle, held).await,
            What::Listen(Wave::Subghz { radio: Subghz::Outside, .. })
            | What::Send(Wave::Subghz { radio: Subghz::Outside, .. }) => {
                self.radio_outside(bench, rings, select, idle, held).await
            }
            _ => self.radio_inside(bench, rings, idle, held).await,
        }
    }

    async fn radio_inside(
        &self,
        bench: &mut Bench,
        rings: &mut Rings<'static>,
        idle: &mut Idle,
        held: Lent<'_>,
    ) -> Result<Ending, End> {
        let law = self.world.country.law();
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
        self.go(Ports { air: &mut Radio::new(&mut half, law), ..idle.ports(self) }, held, None).await
    }

    async fn radio_outside(
        &self,
        bench: &mut Bench,
        rings: &mut Rings<'static>,
        select: Select,
        idle: &mut Idle,
        held: Lent<'_>,
    ) -> Result<Ending, End> {
        let law = self.world.country.law();
        let mut supply = self.take(&self.world.shared.supply).await?;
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
        let lost = pin!(lost(&loan, select.pins()));
        self.go(Ports { air: &mut Radio::new(half, law), ..idle.ports(self) }, held, Some(lost)).await
    }

    async fn field(&self, bench: &mut Bench, field: Field, idle: &mut Idle, held: Lent<'_>) -> Result<Ending, End> {
        let switch = Switch::new();
        let ports = Ports { coil: &mut &switch, ..idle.ports(self) };
        if let Field::Rfid { .. } = field {
            let parts = Rfid {
                timer: bench.timer_1.reborrow(),
                out: &mut bench.rfid_out,
                pull: bench.nfc_or_rfid.reborrow(),
                contact: bench.ibutton.reborrow(),
            };
            return self.go(ports, held, Some(pin!(endless(switch.rfid(parts))))).await;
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
        self.go(ports, held, Some(pin!(endless(switch.nfc(chip))))).await
    }
}

/// Another job took these pins of the header.
async fn lost(pins: &Loan, parts: Parts) -> End {
    pins.lost().await;
    Refused::Busy(owner::user(parts).unwrap_or_default()).into()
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
    #[inline(never)]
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
