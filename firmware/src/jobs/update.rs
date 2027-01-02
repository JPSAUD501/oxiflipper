// SPDX-License-Identifier: GPL-3.0-only

//! Updates, the copies of the settings and the repair, with the chip, the battery and the card of the device.

use core::future::pending;

use embassy_futures::select::{Either, select};
use oxiflipper_app::Tell;
use oxiflipper_area_update::{self as area, Doing, Found, Work, keep, look, recover, wait_for_cable};
use oxiflipper_packages::Asker;
use oxiflipper_ports::{Card, Errands as _, Stop};
use oxiflipper_ui::{Ending, oxi::ProblemCode};
use oxiflipper_whole::Kind;

use crate::{platform::ending, ports::update::Updates, stand::Own};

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

/// In words, for all of them. `cargo budget` says what the deepest needs.
const STACK: usize = 9216 / 4;

async fn go(
    work: &Work,
    updates: &Updates,
    asker: Asker<'_>,
    card: &dyn Card,
    stop: &Stop,
    tell: &Tell<'_, Found>,
) -> Ending {
    let ports = updates.ports(card);
    let mut space = match work {
        Work::Check { .. } | Work::Install { .. } | Work::Restore { .. } | Work::Repair { .. } => {
            let Some(space) = updates.space() else { return Ending::Failed(ProblemCode::TooManyOpen) };
            Some(space)
        }
        _ => None,
    };
    Own::<STACK>
        .run(stop, |here| {
            let doing = Doing { ports, asker, here, tell };
            match (work, space.as_deref_mut()) {
                (_, Some(space)) => area::work(work, doing, space),
                (Work::WaitForCable, _) => wait_for_cable(doing),
                (Work::Recovery(which), _) => recover(*which, doing),
                (Work::Backups | Work::Save { .. }, _) => keep(work, doing),
                _ => look(work, doing),
            }
        })
        .await
}
