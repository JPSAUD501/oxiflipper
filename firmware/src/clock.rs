// SPDX-License-Identifier: GPL-3.0-only

//! The clocks: 64 MHz from the 32 MHz crystal, and the time from the one of 32,768 Hz. The reasons are in
//! docs/architecture/hardware.md.

use cortex_m::peripheral::SCB;
use embassy_stm32::{
    Config, Peripherals, interrupt,
    interrupt::InterruptExt,
    pac::{EXTI, LPTIM1, PWR, RCC, rcc::regs::Hsecr, rcc::vals},
    rcc::{
        AHBPrescaler, APBPrescaler, Hse, HseMode, HsePrescaler, LsConfig, LseConfig, LseDrive, LseMode, Pll, PllMul,
        PllPreDiv, PllQDiv, PllRDiv, PllSource, RtcClockSource, Sysclk, mux,
    },
    time::Hertz,
};

use crate::semaphore::Semaphore;

/// Starts every clock, whatever the firmware before this one left behind.
pub fn start() -> Peripherals {
    forget_a_failure();
    tune_the_crystal();
    let peripherals = embassy_stm32::init(config());
    acknowledge_every_alarm();
    save_power();
    watch_the_crystals();
    // The second core turns the 48 MHz off when it is done with them, unless somebody holds this. It is never given back.
    match Semaphore::Clock48.try_take() {
        Some(held) => core::mem::forget(held),
        None => defmt::warn!("the 48 MHz belong to somebody else"),
    }
    peripherals
}

fn config() -> Config {
    let mut config = Config::default();
    let rcc = &mut config.rcc;
    rcc.hse = Some(Hse { freq: Hertz::mhz(32), mode: HseMode::Oscillator, prescaler: HsePrescaler::Div1 });
    // It feeds the converter of the core voltage, and is what the chip wakes up with.
    rcc.hsi = true;
    rcc.msi = None;
    rcc.hsi48 = None;
    // 32 MHz / 2 * 8 / 2 = 64 MHz
    rcc.pll = Some(Pll {
        source: PllSource::Hse,
        prediv: PllPreDiv::Div2,
        mul: PllMul::Mul8,
        divp: None,
        divq: None,
        divr: Some(PllRDiv::Div2),
    });
    // 32 MHz / 2 * 6 / 2 = 48 MHz, for USB and random numbers.
    rcc.pllsai1 = Some(Pll {
        source: PllSource::Hse,
        prediv: PllPreDiv::Div2,
        mul: PllMul::Mul6,
        divp: None,
        divq: Some(PllQDiv::Div2),
        divr: None,
    });
    rcc.sys = Sysclk::Pll1R;
    rcc.ahb_pre = AHBPrescaler::Div1;
    // The second core stops at 32 MHz.
    rcc.core2_ahb_pre = AHBPrescaler::Div2;
    rcc.shared_ahb_pre = AHBPrescaler::Div1;
    rcc.apb1_pre = APBPrescaler::Div1;
    rcc.apb2_pre = APBPrescaler::Div1;
    // Exactly what upstream sets. Any difference erases the date and what else is kept with it.
    rcc.ls = LsConfig {
        rtc: RtcClockSource::Lse,
        lsi: true,
        lse: Some(LseConfig { frequency: Hertz(32_768), mode: LseMode::Oscillator(LseDrive::High) }),
    };
    rcc.mux.lptim1sel = mux::Lptimsel::Lse;
    rcc.mux.clk48sel = mux::Clk48sel::Pllsai1Q;
    rcc.mux.rngsel = mux::Rngsel::Clk48;
    rcc.mux.adcsel = mux::Adcsel::Sys;
    rcc.mux.rfwkpsel = mux::Rfwkpsel::Lse;
    config
}

/// Clock security turns the slow crystal off for good when it fails, and that lasts through a reset. Turned off here, it
/// is not what [`config`] asks for, so all that is kept with it starts again.
fn forget_a_failure() {
    if RCC.bdcr().read().lsecssd() {
        defmt::warn!("the slow crystal had stopped, so the date is lost");
        PWR.cr1().modify(|w| w.set_dbp(true));
        while !PWR.cr1().read().dbp() {}
        RCC.bdcr().modify(|w| w.set_lsecsson(false));
        RCC.bdcr().modify(|w| w.set_lseon(false));
    }
}

/// The capacitors that the board needs, which the radios are timed by. It has to be done before the crystal starts.
fn tune_the_crystal() {
    const KEY: u32 = 0xcafe_cafe;
    RCC.hsecr().write_value(Hsecr(KEY));
    RCC.hsecr().modify(|w| w.set_hsetune(0x26));
}

/// LPTIM1 says when it has taken an alarm, and Embassy waits for that before it goes on, but on this chip it does not
/// clear what it said about the one before. The next alarm could then be lost while the first is on its way, and with it
/// up to two seconds. This makes the interrupt come, which clears it.
fn acknowledge_every_alarm() {
    LPTIM1.ier().modify(|w| w.set_cmpokie(0, true));
}

fn save_power() {
    RCC.cfgr().modify(|w| w.set_stopwuck(vals::Stopwuck::Hsi));
    RCC.cr().modify(|w| w.set_msion(false));
    RCC.smpscr().modify(|w| {
        w.set_smpssel(vals::Smps::Hsi);
        // With HSI this is a fourth of it, 4 MHz.
        w.set_smpsdiv(1);
    });
    PWR.cr5().modify(|w| w.set_smpsen(true));
}

/// The line that wakes the chip when clock security sees the slow crystal stop.
const SLOW_CRYSTAL: usize = 18;

/// Without the slow crystal no task ever wakes, so the chip starts again. Without the fast one it goes on with HSI and
/// ends in Embassy's `NonMaskableInt`, which panics.
fn watch_the_crystals() {
    RCC.cr().modify(|w| w.set_csson(true));

    RCC.cier().modify(|w| w.set_lsecssie(true));
    EXTI.rtsr(0).modify(|w| w.set_line(SLOW_CRYSTAL, true));
    EXTI.cpu(0).imr(0).modify(|w| w.set_line(SLOW_CRYSTAL, true));
    // SAFETY: its handler is below, and shares nothing with the rest.
    unsafe { interrupt::TAMP_STAMP_LSECSS.enable() };
    // After a drop in power the chip can see a failure that is not there (ES0394, 2.2.2).
    if !RCC.csr().read().borrstf() {
        RCC.bdcr().modify(|w| w.set_lsecsson(true));
    }
}

#[interrupt]
fn TAMP_STAMP_LSECSS() {
    if RCC.cifr().read().lsecssf() {
        RCC.cicr().write(|w| w.set_lsecssc(true));
        EXTI.pr(0).write(|w| w.set_line(SLOW_CRYSTAL, true));
        if !RCC.bdcr().read().lserdy() {
            SCB::sys_reset();
        }
    }
}
