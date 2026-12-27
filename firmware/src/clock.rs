// SPDX-License-Identifier: GPL-3.0-only

//! The clocks: 64 MHz from the 32 MHz crystal, and the time from the one of 32,768 Hz, or from the chip alone when that one
//! does not start. The reasons are in docs/architecture/hardware.md.

use cortex_m::peripheral::{DWT, SCB};
use embassy_stm32::{
    Config, Peripherals, interrupt,
    interrupt::InterruptExt,
    pac::{EXTI, PWR, RCC, RTC, rcc::regs::Hsecr, rcc::vals, rtc::vals::Key},
    rcc::{
        AHBPrescaler, APBPrescaler, Hse, HseMode, HsePrescaler, LsConfig, LseConfig, LseDrive, LseMode, Pll, PllMul,
        PllPreDiv, PllQDiv, PllRDiv, PllSource, RtcClockSource, Sysclk, mux,
    },
    time::Hertz,
};

use crate::semaphore::Semaphore;

/// What was in the part that stays on with the device off, when that has to start from nothing: the registers of the date,
/// and the ones that a program keeps there.
pub struct Saved {
    pub time: u32,
    pub date: u32,
    pub kept: [u32; 20],
}

/// Whether the date and the time of the tasks come from the crystal. Without it both go on, some percent off.
pub fn is_exact() -> bool {
    RCC.bdcr().read().rtcsel() == vals::Rtcsel::Lse
}

/// Starts every clock, whatever the firmware before this one left behind. The cycle counter has to go already.
pub fn start() -> (Peripherals, Option<Saved>) {
    let (is_there, saved) = start_the_slow_crystal();
    tune_the_crystal();
    let mut config = config();
    if !is_there {
        do_without_the_slow_crystal(&mut config);
    }
    let peripherals = embassy_stm32::init(config);
    save_power();
    watch_the_fast_crystal();
    if is_there {
        watch_the_slow_crystal();
    }
    // The second core turns the 48 MHz off when it is done with them, unless somebody holds this. It is never given back.
    match Semaphore::Clock48.try_take() {
        Some(held) => core::mem::forget(held),
        None => defmt::warn!("the 48 MHz belong to somebody else"),
    }
    (peripherals, saved)
}

fn config() -> Config {
    let mut config = Config::default();
    // It also keeps the cycle counter going while the core sleeps, which a key of 1-Wire and the search for an RFID
    // reader measure with.
    config.enable_debug_during_sleep = true;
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
    // Embassy writes this one again after the line above, with what is here. Without it the date has no clock.
    rcc.mux.rtcsel = mux::Rtcsel::Lse;
    rcc.mux.lptim1sel = mux::Lptimsel::Lse;
    rcc.mux.clk48sel = mux::Clk48sel::Pllsai1Q;
    rcc.mux.rngsel = mux::Rngsel::Clk48;
    rcc.mux.adcsel = mux::Adcsel::Sys;
    rcc.mux.rfwkpsel = mux::Rfwkpsel::Lse;
    config
}

/// The part of the chip that needs no crystal, of about 32,000 Hz.
fn do_without_the_slow_crystal(config: &mut Config) {
    let rcc = &mut config.rcc;
    rcc.ls = LsConfig { rtc: RtcClockSource::Lsi, lsi: true, lse: None };
    rcc.mux.rtcsel = mux::Rtcsel::Lsi;
    rcc.mux.lptim1sel = mux::Lptimsel::Lsi;
    // This one cannot have it, so there is no Bluetooth.
    rcc.mux.rfwkpsel = mux::Rfwkpsel::Disable;
}

/// Whether the slow crystal goes, because Embassy waits for it without an end. Clock security turns it off for good when
/// it fails, and that lasts through a reset, or it may not come up at all. Then everything that is kept with it starts from
/// nothing, and the date stood still since the failure. If it does not come then either, the date goes on without it, and
/// each start gives it one more chance.
fn start_the_slow_crystal() -> (bool, Option<Saved>) {
    PWR.cr1().modify(|w| w.set_dbp(true));
    while !PWR.cr1().read().dbp() {}
    let before = RCC.bdcr().read();
    let did_without = before.rtcsel() == vals::Rtcsel::Lsi;
    let starts = !before.lsecssd() && slow_crystal_starts();
    if starts && !did_without {
        return (true, None);
    }
    if !starts && did_without {
        RCC.bdcr().modify(|w| w.set_lseon(false));
        return (false, None);
    }
    let saved = save();
    // The date can only get another clock this way.
    erase();
    let starts = slow_crystal_starts();
    if !starts {
        erase();
    }
    (starts, Some(saved))
}

/// Everything that stays on with the device off.
fn erase() {
    RCC.bdcr().modify(|w| w.set_lsecsson(false));
    RCC.bdcr().modify(|w| w.set_lseon(false));
    RCC.bdcr().modify(|w| w.set_bdrst(true));
    RCC.bdcr().modify(|w| w.set_bdrst(false));
}

fn slow_crystal_starts() -> bool {
    /// In cycles of the 4 MHz that the chip has after a reset, so 2 s. Upstream gives up after 300 ms.
    const PATIENCE: u32 = 8_000_000;
    if RCC.bdcr().read().lserdy() {
        return true;
    }
    RCC.bdcr().modify(|w| w.set_lsedrv(vals::Lsedrv::High));
    RCC.bdcr().modify(|w| w.set_lseon(true));
    let start = DWT::cycle_count();
    while DWT::cycle_count().wrapping_sub(start) < PATIENCE {
        if RCC.bdcr().read().lserdy() {
            return true;
        }
    }
    false
}

/// The copy that a program reads needs the crystal, so this reads the date itself.
fn save() -> Saved {
    RCC.apb1enr1().modify(|w| w.set_rtcapben(true));
    while !RCC.apb1enr1().read().rtcapben() {}
    // The erasing turns it off again.
    RTC.wpr().write(|w| w.set_key(Key::Deactivate1));
    RTC.wpr().write(|w| w.set_key(Key::Deactivate2));
    RTC.cr().modify(|w| w.set_bypshad(true));
    Saved {
        time: RTC.tr().read().0,
        date: RTC.dr().read().0,
        kept: core::array::from_fn(|register| RTC.bkpr(register).read().0),
    }
}

/// The capacitors that the board needs, which the radios are timed by. It has to be done before the crystal starts.
fn tune_the_crystal() {
    const KEY: u32 = 0xcafe_cafe;
    RCC.hsecr().write_value(Hsecr(KEY));
    RCC.hsecr().modify(|w| w.set_hsetune(0x26));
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

/// Without it the chip goes on with HSI and ends in Embassy's `NonMaskableInt`, which panics.
fn watch_the_fast_crystal() {
    RCC.cr().modify(|w| w.set_csson(true));
}

/// Without it no task ever wakes, so the chip starts again.
fn watch_the_slow_crystal() {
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
