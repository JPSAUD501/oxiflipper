// SPDX-License-Identifier: GPL-3.0-only

//! What the core does while no task has anything to do. The reasons are in docs/architecture/hardware.md.

use core::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};

use cortex_m::{
    asm, interrupt,
    peripheral::{DCB, SCB},
};
use embassy_stm32::pac::{DBGMCU, FLASH, PWR, RCC, pwr::vals::Lpms, rcc::vals::Sw};

use crate::{
    calendar,
    held::{Count, Held},
    semaphore::Semaphore,
};

static AWAKE: Count = Count::new();
static IS_LIGHT: AtomicBool = AtomicBool::new(false);
static STOPS: AtomicU32 = AtomicU32::new(0);

/// Until this is dropped, the chip only sleeps lightly: every clock goes on. It is for whoever has a part that needs its
/// clock while no task runs, which is every part but the keys, the clock of the tasks and the one of the date. A
/// [`Turn`](crate::turns::Turn) has it already.
pub fn stay_awake() -> Held {
    AWAKE.hold()
}

/// Whether somebody has a part that needs its clock.
pub fn has_work() -> bool {
    AWAKE.is_held()
}

/// Never sleep deeply, as a person can choose.
pub fn only_lightly(is_light: bool) {
    IS_LIGHT.store(is_light, Relaxed);
}

/// How often the chip slept deeply since the start.
#[cfg_attr(not(test), expect(dead_code, reason = "the page with the battery comes later"))]
pub fn stops() -> u32 {
    STOPS.load(Relaxed)
}

/// Waits for the next interrupt. `main` calls it again and again, below everything else. It comes back at once when
/// `has_work` says that there is something for `main` to do.
pub fn rest(core: &mut SCB, has_work: impl FnOnce() -> bool) {
    // An interrupt ends a sleep also while it is off, and runs right after this, when the clocks are back. So none can
    // give `main` something to do between the question and the sleep.
    interrupt::free(|_| {
        if has_work() {
            return;
        }
        let may_stop = !AWAKE.is_held() && !IS_LIGHT.load(Relaxed) && !DCB::is_debugger_attached();
        if !(may_stop && stop(core)) {
            asm::dsb();
            asm::wfi();
        }
    });
}

/// The deep sleep. Only the slow crystal goes on, and with it the clock of the tasks and the date. It says whether it
/// slept.
fn stop(core: &mut SCB) -> bool {
    // The other core may be changing the clocks, or have a radio at work that needs them. It cannot wake up between the
    // question and the change, because that needs the same semaphore.
    let Some(clocks) = Semaphore::Clocks.try_take().filter(|_| the_other_sleeps()) else {
        return false;
    };
    // The chip wakes up on HSI, so it has to be there before.
    clock_from(Sw::Hsi);
    FLASH.acr().modify(|w| w.set_latency(0));
    while FLASH.acr().read().latency() != 0 {}
    drop(clocks);

    // Embassy keeps the clocks on here for a probe, and none is there now.
    DBGMCU.cr().modify(|w| w.set_dbg_stop(false));
    PWR.cr1().modify(|w| w.set_lpms(Lpms::Stop2));
    // The other core counts too, and would keep the chip from it as it comes. Once it runs, its stack sets this.
    if !PWR.cr4().read().c2boot() {
        PWR.c2cr1().modify(|w| w.set_lpms(Lpms::Stop2));
    }
    core.set_sleepdeep();
    asm::dsb();
    asm::wfi();
    asm::isb();
    core.clear_sleepdeep();

    // The other core may have come back too, and be on its way to the crystal. That takes less than a millisecond.
    let _clocks = loop {
        if let Some(clocks) = Semaphore::Clocks.try_take() {
            break clocks;
        }
    };
    RCC.cr().modify(|w| w.set_hseon(true));
    while !RCC.cr().read().hserdy() {}
    RCC.cr().modify(|w| {
        w.set_pllon(true);
        w.set_pllsai1on(true);
    });
    while !RCC.cr().read().pllrdy() || !RCC.cr().read().pllsai1rdy() {}
    /// What the flash needs at 64 MHz.
    const WAITS: u8 = 3;
    FLASH.acr().modify(|w| w.set_latency(WAITS));
    while FLASH.acr().read().latency() != WAITS {}
    clock_from(Sw::Pll1R);
    calendar::slept();
    STOPS.fetch_add(1, Relaxed);
    true
}

/// Whether the other core sleeps deeply too, or was never let run.
fn the_other_sleeps() -> bool {
    // It keeps this one when it falls asleep before we do, so nobody else has it then.
    !PWR.cr4().read().c2boot() || PWR.extscr().read().c2ds() || Semaphore::Sleep.try_take().is_none()
}

fn clock_from(source: Sw) {
    RCC.cfgr().modify(|w| w.set_sw(source));
    while RCC.cfgr().read().sws() != source {}
}
