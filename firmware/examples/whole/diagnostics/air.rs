// SPDX-License-Identifier: GPL-3.0-only

//! Sub-GHz, with the radio inside and with one on the header.

use core::pin::pin;

use oxiflipper_area_diagnostics::What;
use oxiflipper_firmware_modules::{DiagnosticsPorts as Ports, Lent};
use oxiflipper_ports::bench::{Refused, Subghz, Wave};
use oxiflipper_ui::Ending;

use super::{End, Idle, Test, lost};
use crate::{
    handed,
    platform::sets::{PLACES, dma},
    ports::{
        bench::air::{self, Radio},
        radio::{
            half::{Half, Side},
            wire::{DataWire, Outlets},
        },
    },
    power,
    radios::{
        outside::{Select, Socket, open},
        spi::Wires,
        subghz::{self, Data},
    },
    signals::{Comparator, Lane},
    works::{NO_ROOM, wires},
};

pub async fn run(test: &Test<'_>, held: Lent<'_>) -> Result<Ending, End> {
    match test.what {
        // How the module is wired is in the options of another area, which an order does not say yet.
        What::Listen(Wave::Subghz { radio: Subghz::Outside, .. })
        | What::Send(Wave::Subghz { radio: Subghz::Outside, .. }) => outside(test, handed(), held).await,
        _ => inside(test, held).await,
    }
}

async fn inside(test: &Test<'_>, held: Lent<'_>) -> Result<Ending, End> {
    let law = test.world.country.law();
    let Some(mut space) = test.world.sets().rings::<PLACES>() else { return Ok(NO_ROOM) };
    let bench = &mut *test.take(&test.world.shared.bench).await?;
    let idle = &mut Idle::default();
    // The charger makes noise.
    let _no_charging = power::pause_charging();
    let wires = wires!(bench);
    let mut radio = subghz::inside(wires.for_subghz(), &mut bench.subghz_select, &mut bench.subghz_antenna);
    // Whether the wire of the signal follows the chip shows only here, and no signal ever comes when it does not.
    radio.check(&mut Data::new(bench.subghz_data.reborrow())).map_err(air::refused)?;
    let lane = Lane::new(dma!(bench, space));
    let outlets = Outlets::default();
    let wire = DataWire::new(bench.timer_2.reborrow(), bench.subghz_data.reborrow(), &lane, &outlets);
    let mut half = Half::new("inside", radio, wire, law);
    test.go(Ports { air: &mut Radio::new(&mut half, law), ..idle.ports(test) }, held, None).await
}

async fn outside(test: &Test<'_>, select: Select, held: Lent<'_>) -> Result<Ending, End> {
    let law = test.world.country.law();
    let Some(mut space) = test.world.sets().rings::<PLACES>() else { return Ok(NO_ROOM) };
    let bench = &mut *test.take(&test.world.shared.bench).await?;
    let idle = &mut Idle::default();
    let mut supply = test.take(&test.world.shared.supply).await?;
    let loan = test.pins(select.pins()).await?;
    let mut pins = Socket::of(&loan, select).map_err(|_| Refused::Failed)?;

    let wires = wires!(bench);
    // Both are on the same bus, so the one inside has to hold still.
    let (_inside, bus) = wires.for_both(pins.bus.wires());
    let opened = test.stop.race(|| open(bus, &mut pins.select, pins.data.pin(), &mut supply)).await?;
    let (radio, is_there) = opened;
    is_there.map_err(air::no_module)?;
    let comparator = Comparator::on_header(bench.rfid_comparator.reborrow()).await;
    let lane = Lane::new(dma!(bench, space));
    let (outside, outlets) = ((pins.data.pin(), &comparator), Outlets::default());
    let (timer, inside) = (bench.timer_2.reborrow(), bench.subghz_data.reborrow());
    let (_, wire) = DataWire::both(timer, inside, outside, &lane, &outlets);
    let mut half = Half::new("outside", radio, wire, law);
    let half: &mut dyn Side = &mut half;
    let lost = pin!(lost(&loan, select.pins()));
    test.go(Ports { air: &mut Radio::new(half, law), ..idle.ports(test) }, held, Some(lost)).await
}
