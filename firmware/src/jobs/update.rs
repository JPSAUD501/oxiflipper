// SPDX-License-Identifier: GPL-3.0-only

//! Updates, the copies of the settings and the repair, with the chip, the battery and the card of the device.

use core::future::pending;

use embassy_futures::select::{Either, select};
use oxiflipper_app::Tell;
use oxiflipper_area_update::{Found, Work, install, keep, look, recover, repair, restore, wait_for_cable};
use oxiflipper_packages::Asker;
use oxiflipper_ports::{Card, Stop};
use oxiflipper_ui::{Ending, oxi::ProblemCode};
use oxiflipper_whole::Kind;

use crate::{platform::ending, ports::update::Updates};

/// Does one work to its end. When the device ends meanwhile, all of it is let go of and nothing is said any more, so that
/// the screen stays as it is until then. The device waits for a work that would leave the settings of two times.
pub async fn work(
    work: &Work,
    updates: &Updates,
    asker: Asker<'_>,
    card: &dyn Card,
    stop: &Stop,
    tell: &Tell<'_, Found>,
) -> Ending {
    let is_critical = matches!(work, Work::Restore { .. });
    let kind = if is_critical { Kind::Critical } else { Kind::Job };
    let Some(working) = ending::begin(kind) else { return pending().await };
    let ends = async {
        if is_critical {
            pending::<()>().await;
        }
        ending::begun().await;
    };
    let Either::Second(ending) = select(ends, go(work, updates, asker, card, stop, tell)).await else {
        drop(working);
        return pending().await;
    };
    ending
}

async fn go(
    work: &Work,
    updates: &Updates,
    asker: Asker<'_>,
    card: &dyn Card,
    stop: &Stop,
    tell: &Tell<'_, Found>,
) -> Ending {
    let ports = updates.ports(card);
    match work {
        Work::WaitForCable => return wait_for_cable(ports, stop).await,
        Work::Recovery(which) => return recover(*which, ports, asker, tell).await,
        Work::Backups | Work::Save { .. } => return keep(work, ports, asker, stop, tell).await,
        Work::Check { .. } | Work::Install { .. } | Work::Restore { .. } | Work::Repair { .. } => {}
        _ => return look(work, ports, asker, stop, tell).await,
    }
    let Some(mut space) = updates.space() else { return Ending::Failed(ProblemCode::TooManyOpen) };
    match work {
        Work::Restore { .. } => restore(work, ports, asker, &mut space, stop, tell).await,
        Work::Repair { .. } => repair(work, ports, asker, &mut space, stop, tell).await,
        _ => install(work, ports, asker, &mut space, stop, tell).await,
    }
}
