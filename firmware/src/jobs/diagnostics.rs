// SPDX-License-Identifier: GPL-3.0-only

use core::{convert::Infallible, future::pending};

use embassy_futures::select::{Either, select};
use embassy_stm32::peripherals::PA7;
use oxiflipper_app::{Needs, Tell};
use oxiflipper_area_diagnostics::{
    Found, Held, What, Work,
    job::{self, run, run_reach},
};
use oxiflipper_cc1101::Law;
use oxiflipper_firmware_modules::DiagnosticsPorts as Ports;
use oxiflipper_header::Pin;
use oxiflipper_ports::{
    Card, Stop, Stopped,
    bench::{Field, Refused, Subghz, Wave},
};
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_ui::Permit;

use crate::{
    arena::Arena,
    header::owner::{self, Ask, Loan, Parts},
    platform::{cable::Users, roles::Roles},
    ports::{
        bench::{
            NAME, Nothing,
            air::{self, Radio},
            bluetooth,
            body::Parts as Body,
            cable::{PlugRole, Port},
            coil::{Rfid, Switch},
            inside::Within,
            take,
        },
        card_reader::CardRole,
        clock::Ticking,
        ear::InfraredEar,
        emitter::{InfraredLight, Lamp},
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
    shared::{Shared, Speaker},
    signals::{Comparator, Dma, Lane, Rings},
    speaker::Tones,
};

/// How many places its [`Rings`] have. A signal of the shortest pulses, which are of 50 us, takes 25 ms to fill them.
pub const PLACES: usize = 512;

/// What a work takes, for the runner. The pins of the header are not in it, nor is who has the cable or Bluetooth: whoever
/// has one of those is told to the person by name.
pub const fn needs(work: &Work) -> Needs {
    match work.what {
        What::Signals | What::Bursts => Needs::INFRARED,
        What::Play { .. } => Needs::SPEAKER,
        What::Listen(Wave::Subghz { .. }) | What::Send(Wave::Subghz { .. }) => Needs::SUBGHZ,
        What::Field(Field::Rfid { .. }) => Needs::RFID,
        What::Field(Field::Nfc) => Needs::NFC,
        _ => Needs::NOTHING,
    }
}

/// What there is of the device. All of it is there for as long as the device is on.
pub struct Device<'d> {
    pub shared: &'static Shared,
    pub arena: &'static Arena,
    pub roles: &'static Roles,
    pub users: &'static Users,
    pub plug: &'static PlugRole,
    pub reader: &'static CardRole,
    pub law: &'d Law,
}

/// What the task that runs the jobs lends to one of them.
pub struct Lent<'a> {
    pub device: &'a Device<'a>,
    pub rings: &'a mut Rings<'static>,
    pub card: &'a dyn Card,
    /// How a module on the header is wired, as the person set it for Sub-GHz.
    pub select: Select,
    /// The room of its area.
    pub held: &'a mut Held,
}

/// Does one work of the area, from the moment that it is its turn. Each part comes from its one owner, and rests again when
/// this ends or is dropped.
///
/// `later` is [`Changes::take`](oxiflipper_app::Changes::take), `permit` is the one of the order, and `stop` and `tell` are
/// of the job.
pub async fn work(
    work: &Work,
    later: &dyn Fn() -> Option<Work>,
    permit: Option<&Permit>,
    lent: Lent<'_>,
    stop: &Stop,
    tell: &Tell<'_, Found>,
) -> Result<(), ProblemCode> {
    let Lent { device, rings, card, select, held } = lent;
    let inside = Within::new(device.arena, device.roles);
    let test = Test { work, later, permit, device, inside: &inside, card, stop, tell };
    match test.run(rings, select, held).await {
        Ok(()) | Err(End::Stopped) => Ok(()),
        Err(End::Failed(code)) => Err(code),
        Err(End::Refused(why)) => Err(job::refuse(why, &inside, tell).await),
    }
}

/// Why it ended without being done.
enum End {
    /// The person did not wait for a part.
    Stopped,
    /// A part is not to be had, which nobody was told yet.
    Refused(Refused),
    Failed(ProblemCode),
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
    work: &'t Work,
    later: &'t dyn Fn() -> Option<Work>,
    permit: Option<&'t Permit>,
    device: &'t Device<'t>,
    inside: &'t Within,
    card: &'t dyn Card,
    stop: &'t Stop,
    tell: &'t Tell<'t, Found>,
}

impl Test<'_> {
    async fn run(&self, rings: &mut Rings<'static>, select: Select, held: &mut Held) -> Result<(), End> {
        let Device { shared, users, plug, reader, .. } = *self.device;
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
    async fn go(&self, ports: Ports<'_>, held: &mut Held, beside: impl Future<Output = Infallible>) -> Result<(), End> {
        let Self { work, later, permit, stop, tell, .. } = *self;
        let does = async {
            match &work.what {
                What::Cable | What::Stack | What::Timings(_) | What::Signals | What::Bursts | What::Usb(_) => {
                    run_reach(work, permit, ports.reach(), held, stop, tell).await
                }
                What::Listen(_) | What::Send(_) | What::Hop { .. } | What::Field(_) | What::Card { .. } => {
                    run_reach(work, permit, ports.reach(), held, stop, tell).await
                }
                _ => run(work, later, permit, ports.own(), stop, tell).await,
            }
        };
        match select(does, beside).await {
            Either::First(done) => done.map_err(End::Failed),
            Either::Second(never) => match never {},
        }
    }

    /// The same with pins of the header, which another job can take from it.
    async fn go_on_pins(&self, ports: Ports<'_>, held: &mut Held, pins: &Loan, parts: Parts) -> Result<(), End> {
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

    async fn signals(&self, rings: &mut Rings<'static>, idle: &mut Idle, held: &mut Held) -> Result<(), End> {
        let mut bench = self.stop.race(|| take(&self.device.shared.bench)).await??;
        let bench = &mut *bench;
        let lane = Lane::new(Dma {
            first: bench.dma2_channel_1.reborrow(),
            second: bench.dma2_channel_2.reborrow(),
            rings: rings.reborrow(),
        });
        let mut ear = InfraredEar::new(bench.timer_2.reborrow(), bench.infrared_in.reborrow(), &lane);
        self.go(Ports { ear: &mut ear, ..idle.ports(self) }, held, pending()).await
    }

    async fn bursts(&self, rings: &mut Rings<'static>, idle: &mut Idle, held: &mut Held) -> Result<(), End> {
        let mut bench = self.stop.race(|| take(&self.device.shared.bench)).await??;
        let bench = &mut *bench;
        let parts = Parts::pin(Pin::A7);
        let loan = self.pins(parts).await?;
        let mut pin = loan.lend::<PA7>().map_err(|_| Refused::Failed)?;
        let lane = Lane::new(Dma {
            first: bench.dma2_channel_1.reborrow(),
            second: bench.dma2_channel_2.reborrow(),
            rings: rings.reborrow(),
        });
        let lamp = || Lamp::Module;
        let mut light =
            InfraredLight::new(bench.timer_1.reborrow(), &mut bench.infrared_out, Some(pin.pin()), &lane, &lamp);
        self.go_on_pins(Ports { pin: &mut light, ..idle.ports(self) }, held, &loan, parts).await
    }

    async fn radio_inside(&self, rings: &mut Rings<'static>, idle: &mut Idle, held: &mut Held) -> Result<(), End> {
        let Device { shared, law, .. } = *self.device;
        let mut bench = self.stop.race(|| take(&shared.bench)).await??;
        let bench = &mut *bench;
        // The charger makes noise.
        let _no_charging = power::pause_charging();
        let wires = Wires {
            spi: bench.spi.reborrow(),
            clock: bench.spi_clock.reborrow(),
            input: bench.spi_in.reborrow(),
            output: bench.spi_out.reborrow(),
        };
        let mut radio = subghz::inside(wires.for_subghz(), &mut bench.subghz_select, &mut bench.subghz_antenna);
        // Whether the wire of the signal follows the chip shows only here, and no signal ever comes when it does not.
        radio.check(&mut Data::new(bench.subghz_data.reborrow())).map_err(air::refused)?;
        let lane = Lane::new(Dma {
            first: bench.dma2_channel_1.reborrow(),
            second: bench.dma2_channel_2.reborrow(),
            rings: rings.reborrow(),
        });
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
    ) -> Result<(), End> {
        let Device { shared, law, .. } = *self.device;
        let mut bench = self.stop.race(|| take(&shared.bench)).await??;
        let bench = &mut *bench;
        let mut supply = self.stop.race(|| take(&shared.supply)).await??;
        let loan = self.pins(select.pins()).await?;
        let mut pins = Socket::of(&loan, select).map_err(|_| Refused::Failed)?;

        let wires = Wires {
            spi: bench.spi.reborrow(),
            clock: bench.spi_clock.reborrow(),
            input: bench.spi_in.reborrow(),
            output: bench.spi_out.reborrow(),
        };
        // Both are on the same bus, so the one inside has to hold still.
        let (_inside, bus) = wires.for_both(pins.bus.wires());
        let opened = self.stop.race(|| open(bus, &mut pins.select, pins.data.pin(), &mut supply)).await?;
        let (radio, is_there) = opened;
        is_there.map_err(air::no_module)?;
        let comparator = Comparator::on_header(bench.rfid_comparator.reborrow()).await;
        let lane = Lane::new(Dma {
            first: bench.dma2_channel_1.reborrow(),
            second: bench.dma2_channel_2.reborrow(),
            rings: rings.reborrow(),
        });
        let (outside, outlets) = ((pins.data.pin(), &comparator), Outlets::default());
        let (timer, inside) = (bench.timer_2.reborrow(), bench.subghz_data.reborrow());
        let (_, wire) = DataWire::both(timer, inside, outside, &lane, &outlets);
        let mut half = Half::new("outside", radio, wire, law);
        let half: &mut dyn Side = &mut half;
        self.go_on_pins(Ports { air: &mut Radio::new(half, law), ..idle.ports(self) }, held, &loan, select.pins()).await
    }

    async fn bluetooth(&self, idle: &mut Idle, held: &mut Held) -> Result<(), End> {
        let roles = self.device.roles;
        let hold = self.stop.race(|| bluetooth::take(roles)).await??;
        let radio = bluetooth::Radio::new();
        self.go(Ports { air: &mut &radio, ..idle.ports(self) }, held, radio.tend(&hold, roles.bluetooth())).await
    }

    async fn field(&self, field: Field, idle: &mut Idle, held: &mut Held) -> Result<(), End> {
        let mut bench = self.stop.race(|| take(&self.device.shared.bench)).await??;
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
                wires: Wires {
                    spi: bench.spi.reborrow(),
                    clock: bench.spi_clock.reborrow(),
                    input: bench.spi_in.reborrow(),
                    output: bench.spi_out.reborrow(),
                },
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
