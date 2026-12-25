// SPDX-License-Identifier: GPL-3.0-only

//! How many volts are on a pin. As upstream sets it up: 64 looks of 247.5 beats each for one value, which takes 0.26 ms.

use core::{future::poll_fn, task::Poll};

use cortex_m::peripheral::DWT;
use embassy_stm32::{
    interrupt::{self, InterruptExt},
    pac::{
        self,
        adc::vals::{Ovsr, SampleTime},
        adccommon::vals::Ckmode,
        vrefbuf::vals::{Hiz, Vrs},
    },
    peripherals::ADC1,
    rcc,
};
use embassy_sync::waitqueue::AtomicWaker;
use embassy_time::{Duration, Instant, Timer};
use oxiflipper_header::{Factory, Scale};

use super::{Claim, Header, Loose, Parts, Refusal};

/// What it can look at that is no pin.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Inside {
    /// About 1.2 V that do not change. The factory measured them: see [`Factory::compares_with`].
    Reference = 0,
    /// The thermometer of the chip: see [`Factory::heat`].
    Heat = 17,
    /// A third of what feeds the date.
    Backup = 18,
}

/// It is off, and its reference too, once this is dropped.
pub struct Converter<'h> {
    scale: Scale,
    _claim: Claim<'h>,
}

static DONE: AtomicWaker = AtomicWaker::new();

#[embassy_stm32::interrupt]
fn ADC1() {
    // The value stays there to read, and reading it clears the flag.
    pac::ADC1.ier().write(|w| w.set_eocie(false));
    DONE.wake();
}

/// How long the reference and the converter may take to start. Upstream gives them 500 ms.
const PATIENCE: Duration = Duration::from_millis(500);

impl<'h> Converter<'h> {
    pub async fn new(header: &'h Header<'_>, scale: Scale) -> Result<Self, Refusal> {
        // From here on, dropping it puts everything back.
        let converter = Self { scale, _claim: header.claim(Parts::CONVERTER)? };

        let (voltage, trim) = match scale {
            Scale::Fine => (Vrs::Vref0, factory::TRIM_FINE),
            Scale::Wide => (Vrs::Vref1, factory::TRIM_WIDE),
        };
        pac::VREFBUF.csr().modify(|w| w.set_vrs(voltage));
        // SAFETY: the factory's values are always there to read.
        pac::VREFBUF.ccr().write(|w| w.set_trim(unsafe { trim.read_volatile() } & 0x3f));
        pac::VREFBUF.csr().modify(|w| {
            w.set_envr(true);
            w.set_hiz(Hiz::Connected);
        });
        until(|| pac::VREFBUF.csr().read().vrr()).await?;

        rcc::enable_and_reset::<ADC1>();
        pac::ADC1_COMMON.ccr().write(|w| {
            w.set_ckmode(Ckmode::SyncDiv1);
            w.set_vrefen(true);
            w.set_tsen(true);
            w.set_vbaten(true);
        });
        let adc = pac::ADC1;
        adc.cfgr().write(|w| w.set_ovrmod(true));
        adc.cfgr2().write(|w| {
            w.set_rovse(true);
            w.set_ovsr(Ovsr::Mul64);
            w.set_ovss(6);
        });
        for channel in 0..19 {
            adc.smpr(channel / 10).modify(|w| w.set_smp(channel % 10, SampleTime::Cycles247_5));
        }
        adc.cr().modify(|w| w.set_deeppwd(false));
        adc.cr().modify(|w| w.set_advregen(true));
        // Its regulator needs 20 µs, and the thermometer 120. This is at least one tick of 30 µs more than that.
        Timer::after_millis(1).await;
        adc.cr().modify(|w| w.set_adcal(true));
        until(|| !adc.cr().read().adcal()).await?;
        // It does not take the next bit within four of its beats (RM0434).
        cortex_m::asm::delay(8);
        adc.isr().write(|w| w.set_adrdy(true));
        adc.cr().modify(|w| w.set_aden(true));
        until(|| adc.isr().read().adrdy()).await?;
        // SAFETY: its handler is above, and shares only a waker.
        unsafe { interrupt::ADC1.enable() };
        Ok(converter)
    }

    pub const fn scale(&self) -> Scale {
        self.scale
    }

    /// From 0 to 4095, which is all of the scale. The pin is analog after this.
    pub async fn read(&mut self, pin: &mut Loose<'_>) -> Result<u16, Refusal> {
        let channel = pin.pin().channel().ok_or(Refusal::Unable)?;
        pin.let_go();
        Ok(convert(channel).await)
    }

    pub async fn read_inside(&mut self, what: Inside) -> u16 {
        convert(what as u8).await
    }

    pub fn factory() -> Factory {
        // SAFETY: the factory's values are always there to read.
        unsafe {
            Factory {
                reference: factory::REFERENCE.read_volatile(),
                cold: factory::COLD.read_volatile(),
                hot: factory::HOT.read_volatile(),
            }
        }
    }
}

/// Where the factory wrote what it measured on this chip (Read in ST's `stm32wbxx_ll_adc.h` and `stm32wbxx_ll_system.h`).
mod factory {
    pub const TRIM_FINE: *const u8 = 0x1fff_75f0 as _;
    pub const TRIM_WIDE: *const u8 = 0x1fff_7530 as _;
    pub const REFERENCE: *const u16 = 0x1fff_75aa as _;
    pub const COLD: *const u16 = 0x1fff_75a8 as _;
    pub const HOT: *const u16 = 0x1fff_75ca as _;
}

async fn convert(channel: u8) -> u16 {
    let adc = pac::ADC1;
    if adc.cr().read().adstart() {
        // Somebody dropped the last one halfway.
        adc.cr().modify(|w| w.set_adstp(true));
        while adc.cr().read().adstart() {}
    }
    adc.isr().write(|w| w.set_eoc(true));
    adc.sqr1().write(|w| w.set_sq(0, channel));
    adc.cr().modify(|w| w.set_adstart(true));
    poll_fn(|context| {
        DONE.register(context.waker());
        if adc.isr().read().eoc() {
            return Poll::Ready(());
        }
        adc.ier().write(|w| w.set_eocie(true));
        Poll::Pending
    })
    .await;
    adc.dr().read().rdata()
}

async fn until(is_so: impl Fn() -> bool) -> Result<(), Refusal> {
    // Most take a few microseconds.
    let start = DWT::cycle_count();
    while DWT::cycle_count().wrapping_sub(start) < 64 * 20 {
        if is_so() {
            return Ok(());
        }
    }
    let end = Instant::now() + PATIENCE;
    while !is_so() {
        if Instant::now() > end {
            return Err(Refusal::Broken);
        }
        Timer::after_millis(1).await;
    }
    Ok(())
}

impl Drop for Converter<'_> {
    fn drop(&mut self) {
        rcc::disable::<ADC1>();
        rcc::enable_and_reset::<ADC1>();
        rcc::disable::<ADC1>();
        // As upstream leaves it.
        pac::VREFBUF.csr().write(|w| {
            w.set_envr(false);
            w.set_hiz(Hiz::HighZ);
        });
    }
}
