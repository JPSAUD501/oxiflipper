// SPDX-License-Identifier: GPL-3.0-only

use core::task::{Context, Poll};

use embassy_time::{Duration, Instant};
use oxiflipper_ports::Clock;
use oxiflipper_storage::Stamp;

use crate::calendar;

/// The time of the tasks, and the date. Only a task may wait with it: what an interrupt polls by itself has no place in
/// the queue of the timer.
pub struct Ticking;

impl Clock for Ticking {
    fn now(&self) -> u64 {
        Instant::now().as_millis()
    }

    fn date(&self) -> Stamp {
        calendar::now()
    }

    fn poll_until(&self, cx: &mut Context<'_>, moment: u64) -> Poll<()> {
        if self.now() >= moment {
            return Poll::Ready(());
        }
        // A tick is no whole part of a millisecond, and the one that is right before it still says the one before.
        let tick = Instant::try_from_millis(moment).and_then(|tick| tick.checked_add(Duration::from_ticks(1)));
        embassy_time_driver::schedule_wake(tick.unwrap_or(Instant::MAX).as_ticks(), cx.waker());
        Poll::Pending
    }
}
