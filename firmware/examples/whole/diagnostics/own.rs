// SPDX-License-Identifier: GPL-3.0-only

//! What is inside of the device.

use core::pin::pin;

use oxiflipper_area_diagnostics::What;
use oxiflipper_firmware_modules::{DiagnosticsPorts as Ports, Lent};
use oxiflipper_ui::Ending;

use super::{End, Idle, Test, endless};
use crate::{people::World, ports::bench::body::Parts as Body, shared::Speaker, speaker::Tones};

pub async fn run(test: &Test<'_>, held: Lent<'_>) -> Result<Ending, End> {
    let World { shared, .. } = *test.world;
    let idle = &mut Idle::default();
    match test.what {
        What::Power => test.go(idle.ports(test), held, Some(pin!(endless(test.inside.look_at_power())))).await,
        What::Registers => {
            test.stop.race(|| test.inside.read_registers(&shared.bus)).await?;
            let reads = pin!(endless(test.inside.keep_reading(&shared.bus)));
            test.go(idle.ports(test), held, Some(reads)).await
        }
        What::Lamp(_) | What::Panel(_) => {
            test.go(Ports { body: &mut Body::default(), ..idle.ports(test) }, held, None).await
        }
        What::Shake => {
            let mut motor = test.take(&shared.motor).await?;
            test.go(Ports { body: &mut Body::motor(&mut motor), ..idle.ports(test) }, held, None).await
        }
        What::Play { .. } => {
            let mut speaker = test.take(&shared.speaker).await?;
            let Speaker { timer, pin, .. } = &mut *speaker;
            let mut pin = pin.lend();
            let tones = Tones::new(timer.reborrow(), pin.pin());
            test.go(Ports { body: &mut Body::speaker(tones), ..idle.ports(test) }, held, None).await
        }
        _ => test.go(idle.ports(test), held, None).await,
    }
}
