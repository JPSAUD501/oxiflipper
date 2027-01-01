// SPDX-License-Identifier: GPL-3.0-only

//! How many volts are on a pin. As upstream sets it up: 64 looks of 247.5 beats each for one value, which takes 0.26 ms.

use core::{
    future::{Future, poll_fn},
    pin::Pin as Pinned,
    task::{Context, Poll, ready},
};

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
use embassy_time::{Instant, Timer};
use oxiflipper_header::{Factory, Parts, Scale};

use super::{Claim, Header, Loose, PATIENCE, Refusal, soon};
use crate::{held::Held, sleep};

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
    step: Step,
    /// When it looks again whether the step is over, and when it gives up.
    next_look: Timer,
    end: Instant,
    /// The channel that it converts now, for who did not wait for the end yet.
    channel: Option<u8>,
    _claim: Claim<'h>,
    _awake: Held,
}

/// What it waits for until it can convert.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Step {
    Reference,
    Regulator,
    Calibration,
    Start,
    Ready,
}

static DONE: AtomicWaker = AtomicWaker::new();

#[embassy_stm32::interrupt]
fn ADC1() {
    // The value stays there to read, and reading it clears the flag.
    pac::ADC1.ier().write(|w| w.set_eocie(false));
    DONE.wake();
}

impl<'h> Converter<'h> {
    /// It starts with the first [`poll_ready`](Self::poll_ready) of the ones that a job waits for.
    pub fn begin(header: &Header<'h>, scale: Scale) -> Result<Self, Refusal> {
        let claim = header.claim(Parts::CONVERTER)?;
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
        Ok(Self {
            scale,
            step: Step::Reference,
            next_look: Timer::after_millis(1),
            end: Instant::now() + PATIENCE,
            channel: None,
            _claim: claim,
            _awake: sleep::stay_awake(),
        })
    }

    pub async fn new(header: &Header<'h>, scale: Scale) -> Result<Self, Refusal> {
        let mut converter = Self::begin(header, scale)?;
        poll_fn(|context| converter.poll_ready(context)).await?;
        Ok(converter)
    }

    /// Waits until it can convert.
    pub fn poll_ready(&mut self, context: &mut Context<'_>) -> Poll<Result<(), Refusal>> {
        let adc = pac::ADC1;
        loop {
            let is_over = match self.step {
                Step::Reference => soon(|| pac::VREFBUF.csr().read().vrr()),
                // Its regulator needs 20 µs, and the thermometer 120. This is at least one tick of 30 µs more than that.
                Step::Regulator => {
                    ready!(Pinned::new(&mut self.next_look).poll(context));
                    true
                }
                Step::Calibration => soon(|| !adc.cr().read().adcal()),
                Step::Start => soon(|| adc.isr().read().adrdy()),
                Step::Ready => return Poll::Ready(Ok(())),
            };
            if !is_over {
                if Instant::now() > self.end {
                    return Poll::Ready(Err(Refusal::Broken));
                }
                ready!(Pinned::new(&mut self.next_look).poll(context));
                self.next_look = Timer::after_millis(1);
                continue;
            }
            self.step = match self.step {
                Step::Reference => {
                    turn_on();
                    self.next_look = Timer::after_millis(1);
                    Step::Regulator
                }
                Step::Regulator => {
                    adc.cr().modify(|w| w.set_adcal(true));
                    self.next_look = Timer::after_millis(1);
                    Step::Calibration
                }
                Step::Calibration => {
                    // It does not take the next bit within four of its beats (RM0434).
                    cortex_m::asm::delay(8);
                    adc.isr().write(|w| w.set_adrdy(true));
                    adc.cr().modify(|w| w.set_aden(true));
                    Step::Start
                }
                Step::Start | Step::Ready => {
                    // SAFETY: its handler is above, and shares only a waker.
                    unsafe { interrupt::ADC1.enable() };
                    Step::Ready
                }
            };
        }
    }

    pub const fn scale(&self) -> Scale {
        self.scale
    }

    /// From 0 to 4095, which is all of the scale. The pin is analog after this.
    pub async fn read(&mut self, pin: &mut Loose<'_>) -> Result<u16, Refusal> {
        let channel = pin.pin().channel().ok_or(Refusal::Unable)?;
        pin.let_go();
        Ok(self.convert(channel).await)
    }

    pub async fn read_inside(&mut self, what: Inside) -> u16 {
        self.convert(what as u8).await
    }

    /// Of a pin that goes on with what it does, or rests already.
    pub async fn convert(&mut self, channel: u8) -> u16 {
        // One that somebody dropped halfway is of another time.
        self.channel = None;
        poll_fn(|context| self.poll_channel(context, channel)).await
    }

    /// From 0 to 4095, for one that is [ready](Self::poll_ready). The first call for a channel starts it.
    pub fn poll_channel(&mut self, context: &mut Context<'_>, channel: u8) -> Poll<u16> {
        let adc = pac::ADC1;
        if self.channel != Some(channel) {
            if adc.cr().read().adstart() {
                adc.cr().modify(|w| w.set_adstp(true));
                while adc.cr().read().adstart() {}
            }
            adc.isr().write(|w| w.set_eoc(true));
            adc.sqr1().write(|w| w.set_sq(0, channel));
            adc.cr().modify(|w| w.set_adstart(true));
            self.channel = Some(channel);
        }
        DONE.register(context.waker());
        if !adc.isr().read().eoc() {
            adc.ier().write(|w| w.set_eocie(true));
            return Poll::Pending;
        }
        self.channel = None;
        Poll::Ready(adc.dr().read().rdata())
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

/// With the voltage that it compares with, and all that it can look at inside.
fn turn_on() {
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
