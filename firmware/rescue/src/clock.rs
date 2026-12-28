// SPDX-License-Identifier: GPL-3.0-only

use core::sync::atomic::{AtomicU32, Ordering};

use cortex_m::{asm, peripheral::DWT};
use stm32_metapac::{
    FLASH, RCC,
    rcc::vals::{Hpre, Pllm, Plln, Pllr, Pllsrc, Ppre, Sw},
};

/// In MHz. After a reset the chip runs at 4.
static SPEED: AtomicU32 = AtomicU32::new(4);

/// At least as long as this.
pub fn wait(micros: u32) {
    let speed = SPEED.load(Ordering::Relaxed);
    // In parts, because the beats of a minute are more than the number can be.
    for _ in 0..micros / 1000 {
        asm::delay(1000 * speed);
    }
    asm::delay(micros % 1000 * speed + 1);
}

/// For [`beats`], which stands still before this.
pub fn count_beats() {
    if let Some(mut core) = cortex_m::Peripherals::take() {
        core.DCB.enable_trace();
        core.DWT.enable_cycle_counter();
    }
}

/// The beats since some moment, up to a minute and around again.
pub fn beats() -> u32 {
    DWT::cycle_count()
}

/// How many of them these milliseconds have.
pub fn beats_of(milliseconds: u32) -> u32 {
    milliseconds * 1000 * SPEED.load(Ordering::Relaxed)
}

/// The clock of 16 MHz goes, for whoever takes it.
pub(crate) fn start_16() {
    RCC.cr().modify(|w| w.set_hsion(true));
    while !RCC.cr().read().hsirdy() {}
}

/// The clock of 16 MHz is off, as after a reset. The chip does not hear this while it runs from it.
pub(crate) fn forget() {
    RCC.cr().modify(|w| w.set_hsion(false));
}

/// 16 MHz without a crystal, whatever ran before. The flash still answers at once at this speed.
pub fn run_at_16() {
    start_16();
    RCC.cfgr().modify(|w| w.set_sw(Sw::Hsi));
    while RCC.cfgr().read().sws() != Sw::Hsi {}
    RCC.cfgr().modify(|w| {
        w.set_hpre(Hpre::Div1);
        w.set_ppre1(Ppre::Div1);
        w.set_ppre2(Ppre::Div1);
    });
    SPEED.store(16, Ordering::Relaxed);
}

/// 64 MHz, made from the same.
pub fn run_at_64() {
    run_at_16();
    // The two parts share what they are fed with, which only changes while both are off.
    RCC.cr().modify(|w| {
        w.set_pllon(false);
        w.set_pllsai1on(false);
    });
    while RCC.cr().read().pllrdy() || RCC.cr().read().pllsai1rdy() {}
    // 16 MHz / 2 * 16 / 2
    RCC.pllcfgr().write(|w| {
        w.set_pllsrc(Pllsrc::Hsi);
        w.set_pllm(Pllm::Div2);
        w.set_plln(Plln::Mul16);
        w.set_pllr(Pllr::Div2);
        w.set_pllren(true);
    });
    RCC.cr().modify(|w| w.set_pllon(true));
    while !RCC.cr().read().pllrdy() {}
    FLASH.acr().modify(|w| w.set_latency(3));
    while FLASH.acr().read().latency() != 3 {}
    RCC.cfgr().modify(|w| w.set_sw(Sw::Pll1R));
    while RCC.cfgr().read().sws() != Sw::Pll1R {}
    SPEED.store(64, Ordering::Relaxed);
}

/// The next speed of the card's wires that is no faster than this, as the number of halvings after the first.
pub(crate) fn halvings(kilohertz: u32) -> u8 {
    let speed = 1000 * SPEED.load(Ordering::Relaxed);
    (0..7).find(|halvings| speed >> (halvings + 1) <= kilohertz).unwrap_or(7)
}
