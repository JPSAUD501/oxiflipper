// SPDX-License-Identifier: GPL-3.0-only

//! Restarts a device whose tasks do not run any more. Two things watch, because the first one can say what hung and the
//! second one needs nothing that could hang too:
//!
//! - The interrupt of the clock of the tasks looks whether they still take their turns. When they do not, it asks for an
//!   interrupt that comes right after it, over the task that hangs. `crash.rs` keeps what that one was doing.
//! - The watchdog of the chip restarts it when that interrupt does not come either.

use core::sync::atomic::{AtomicU32, Ordering::Relaxed};

use embassy_stm32::{
    Peri, interrupt,
    interrupt::{InterruptExt, Priority},
    pac::{self, iwdg::vals::Key},
    peripherals::IWDG,
    wdg::IndependentWatchdog,
};
use embassy_time::{Instant, Timer};

/// How long the tasks may not take their turns, in seconds. A task never keeps the others waiting for longer than a frame.
const PATIENCE: u32 = 4;
/// How long the watchdog of the chip waits, in microseconds.
const LAST: u32 = 8_000_000;

/// When the tasks last took their turns, in seconds, and 0 while nobody watches.
static SEEN: AtomicU32 = AtomicU32::new(0);

/// From here on there is no way to stop watching, except a restart.
pub fn start(watchdog: Peri<'static, IWDG>) {
    // It would restart a chip that a probe holds.
    pac::DBGMCU.apb1fzr1().modify(|w| w.set_iwdg(true));
    IndependentWatchdog::new(watchdog, LAST).unleash();
    // Above the tasks, so that it can stop them, and below everything else. Its handler is in `crash.rs`.
    interrupt::WWDG.set_priority(Priority::P14);
    // SAFETY: the handler shares nothing with anybody, because nothing goes on after it.
    unsafe { interrupt::WWDG.enable() };
    seen();
}

fn seen() {
    SEEN.store(Instant::now().as_secs() as u32 + 1, Relaxed);
}

/// Takes a turn like every other task.
#[embassy_executor::task(name = "watch", embassy_executor = oxiflipper_firmware_lasting)]
pub async fn run() {
    loop {
        seen();
        Timer::after_secs(1).await;
    }
}

/// Called with the seconds since the start, at least once a second.
pub fn look(now: u64) {
    let now = now as u32;
    match SEEN.load(Relaxed) {
        0 => {}
        seen if now + 1 > seen + PATIENCE => interrupt::WWDG.pend(),
        _ => pac::IWDG.kr().write(|w| w.set_key(Key::Reset)),
    }
}
