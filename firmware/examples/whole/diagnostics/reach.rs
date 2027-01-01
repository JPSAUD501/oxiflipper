// SPDX-License-Identifier: GPL-3.0-only

//! What goes out of the device, but for Sub-GHz.

use core::pin::pin;

use oxiflipper_area_diagnostics::What;
use oxiflipper_firmware_modules::{DiagnosticsPorts as Ports, Lent};
use oxiflipper_header::Pin;
use oxiflipper_ports::bench::Field;
use oxiflipper_ui::Ending;

use super::{End, Idle, Test, endless, lost};
use crate::{
    bench::Bench,
    header::owner::Parts,
    people::World,
    platform::sets::{PLACES, dma},
    ports::{
        bench::{
            bluetooth,
            cable::Port,
            coil::{Rfid, Switch},
        },
        ear::InfraredEar,
        emitter::{InfraredLight, Lamp, ModulePin},
    },
    radios::{nfc, spi::Wires},
    signals::Lane,
    works::{NO_ROOM, wires},
};

pub async fn run(test: &Test<'_>, held: Lent<'_>) -> Result<Ending, End> {
    let World { shared, users, at_cable, plug_role, reader_role, roles, .. } = *test.world;
    let mut cable = Port::new(users, at_cable.plug.of, plug_role);
    let idle = &mut Idle::default();
    match test.what {
        What::Cable | What::Usb(_) => test.go(Ports { cable: &mut cable, ..idle.ports(test) }, held, None).await,
        What::Card { .. } => {
            let reader = &mut at_cable.reader.of.port(users, reader_role);
            test.go(Ports { cable: &mut cable, reader, ..idle.ports(test) }, held, None).await
        }
        What::Signals => {
            let Some(mut space) = test.world.sets().rings::<PLACES>() else { return Ok(NO_ROOM) };
            let bench = &mut *test.take(&shared.bench).await?;
            let lane = Lane::new(dma!(bench, space));
            let mut ear = InfraredEar::new(bench.timer_2.reborrow(), bench.infrared_in.reborrow(), &lane);
            test.go(Ports { ear: &mut ear, ..idle.ports(test) }, held, None).await
        }
        What::Bursts => {
            let Some(mut space) = test.world.sets().rings::<PLACES>() else { return Ok(NO_ROOM) };
            let bench = &mut *test.take(&shared.bench).await?;
            let parts = Parts::pin(Pin::A7);
            let loan = test.pins(parts).await?;
            let lane = Lane::new(dma!(bench, space));
            let lamp = || Lamp::Module;
            let (timer, pin) = (bench.timer_1.reborrow(), ModulePin::Loan(&loan));
            let mut light = InfraredLight::new(timer, &mut bench.infrared_out, pin, &lane, &lamp);
            let lost = pin!(lost(&loan, parts));
            test.go(Ports { pin: &mut light, ..idle.ports(test) }, held, Some(lost)).await
        }
        What::Field(at) => field(test, &mut *test.take(&shared.bench).await?, *at, idle, held).await,
        _ => {
            let hold = test.stop.race(|| bluetooth::take(roles)).await??;
            let radio = bluetooth::Radio::new();
            let tends = pin!(endless(radio.tend(&hold, roles.bluetooth())));
            test.go(Ports { air: &mut &radio, ..idle.ports(test) }, held, Some(tends)).await
        }
    }
}

async fn field(
    test: &Test<'_>,
    bench: &mut Bench,
    field: Field,
    idle: &mut Idle,
    held: Lent<'_>,
) -> Result<Ending, End> {
    let switch = Switch::new();
    let ports = Ports { coil: &mut &switch, ..idle.ports(test) };
    if let Field::Rfid { .. } = field {
        let parts = Rfid {
            timer: bench.timer_1.reborrow(),
            out: &mut bench.rfid_out,
            pull: bench.nfc_or_rfid.reborrow(),
            contact: bench.ibutton.reborrow(),
        };
        return test.go(ports, held, Some(pin!(endless(switch.rfid(parts))))).await;
    }
    let chip = nfc::nfc(
        nfc::Parts {
            wires: wires!(bench),
            select: &mut bench.nfc_select,
            interrupt: bench.nfc_or_rfid.reborrow(),
            line: bench.line_2.reborrow(),
            line_interrupt: &mut bench.line_2_interrupt,
            rise: &bench.line_2_rise,
        },
        nfc::Clock::new(),
    );
    test.go(ports, held, Some(pin!(endless(switch.nfc(chip))))).await
}
