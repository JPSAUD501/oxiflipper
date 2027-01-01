// SPDX-License-Identifier: GPL-3.0-only

//! The converter again and again, by itself: TIM1 says when it looks at the next pin, and DMA brings what it saw to a
//! ring.

use embassy_stm32::{
    pac::{
        self,
        adc::vals::{Dmacfg, Exten, Ovsr, SampleTime},
        bdma::vals,
        timer::vals::Mms,
    },
    peripherals::TIM1,
    rcc,
};
use embassy_time::Instant;
use oxiflipper_header::{Duty, Parts, Pulses};

use super::{Claim, Header, Loose, Refusal, converter::Converter};
use crate::turns::stop;

/// The most pins that can be measured.
pub const PINS: usize = 6;
/// How many values the ring has, so that whole rounds of any number of pins fit.
const RING: usize = 1_020;
/// So many bytes it takes.
pub const BYTES: usize = RING * 2;
/// With more than this unread, some may be lost by the time that they are read.
const MOST: u64 = RING as u64 * 7 / 8;
/// The third channel of the second DMA.
const CHANNEL: usize = 2;
/// What DMAMUX1 calls the converter, and what the converter calls TIM1 going round (Read in RM0434 and in ST's
/// `stm32wbxx_ll_adc.h`).
const FROM_CONVERTER: u8 = 5;
const FROM_TIMER_1: u8 = 9;

pub struct Samples<'h, M> {
    converter: Converter<'h>,
    /// Given back after DMA stopped.
    ring: Option<M>,
    values: *const u16,
    count: usize,
    /// How many values a second, in thousandths.
    millihertz: u64,
    /// The next one to read.
    at: usize,
    /// How many there were at the last look, and when that was.
    unread: usize,
    looked: Instant,
    _pins: [Option<Loose<'h>>; PINS],
    _claim: Claim<'h>,
}

impl<'h, M: AsMut<[u8]>> Samples<'h, M> {
    /// Beats for one look at a pin, with as short a time as is good for what is wired directly to it: 47.5 to fill its
    /// capacitor and 12.5 to compare.
    const LOOK: u32 = 60;
    pub const FASTEST: u32 = 1_000_000;

    /// `converter` is ready, and `ring` has [`BYTES`], which begin where a value of two bytes can, and which stay
    /// where they are when it moves. The pins are measured by turns.
    pub fn new(
        header: &Header<'h>,
        converter: Converter<'h>,
        mut pins: [Option<Loose<'h>>; PINS],
        hertz: u32,
        mut ring: M,
    ) -> Result<Self, Refusal> {
        let half = Duty::percent(50).ok_or(Refusal::Unable)?;
        let round = Pulses::on_a7(hertz, half).filter(|_| hertz <= Self::FASTEST).ok_or(Refusal::Unable)?;
        let values = ring.as_mut().get_mut(..BYTES).ok_or(Refusal::Unable)?.as_ptr().cast::<u16>();
        if !values.is_aligned() {
            return Err(Refusal::Unable);
        }
        let claim = header.claim(Parts::TIMER_1)?;
        let mut channels = [0; PINS];
        let mut count = 0;
        for pin in pins.iter_mut().flatten() {
            channels[count] = pin.pin().channel().ok_or(Refusal::Unable)?;
            pin.let_go();
            count += 1;
        }
        if count == 0 {
            return Err(Refusal::Unable);
        }
        let adc = pac::ADC1;
        // As many looks for one value as there is time for, and as long ones.
        let beats = round.divider * round.period;
        let (time, look) =
            if beats > 64 * 260 { (SampleTime::Cycles247_5, 260) } else { (SampleTime::Cycles47_5, Self::LOOK) };
        let looks = (beats / look).clamp(1, 64).ilog2();
        for channel in channels.into_iter().take(count).map(usize::from) {
            adc.smpr(channel / 10).modify(|w| w.set_smp(channel % 10, time));
        }
        adc.cfgr2().write(|w| {
            if looks > 0 {
                w.set_rovse(true);
                w.set_ovsr(Ovsr::from_bits(looks as u8 - 1));
                w.set_ovss(looks as u8);
            }
        });
        adc.sqr1().write(|w| {
            w.set_l(count as u8 - 1);
            for (place, channel) in channels.iter().take(count.min(4)).enumerate() {
                w.set_sq(place, *channel);
            }
        });
        adc.sqr2().write(|w| {
            for (place, channel) in channels.iter().take(count).skip(4).enumerate() {
                w.set_sq(place, *channel);
            }
        });
        adc.cfgr().write(|w| {
            w.set_ovrmod(true);
            w.set_dmaen(true);
            w.set_dmacfg(Dmacfg::Circular);
            w.set_exten(Exten::RisingEdge);
            w.set_extsel(FROM_TIMER_1);
            // One pin each time, and not all of them.
            w.set_discen(true);
            w.set_discnum(0);
        });

        stop(pac::DMA2, [CHANNEL]);
        pac::DMAMUX1.ccr(7 + CHANNEL).write(|w| w.set_dmareq_id(FROM_CONVERTER));
        let ch = pac::DMA2.ch(CHANNEL);
        ch.par().write_value(adc.dr().as_ptr() as u32);
        ch.mar().write_value(values as u32);
        ch.ndtr().write(|w| w.set_ndt(RING as u32));
        ch.cr().write(|w| {
            w.set_circ(true);
            w.set_minc(true);
            w.set_psize(vals::Size::Bits16);
            w.set_msize(vals::Size::Bits16);
            w.set_pl(vals::Pl::High);
            w.set_en(true);
        });

        rcc::enable_and_reset::<TIM1>();
        let timer = pac::TIM1;
        timer.psc().write_value((round.divider - 1) as u16);
        timer.arr().write(|w| w.set_arr((round.period - 1) as u16));
        timer.egr().write(|w| w.set_ug(true));
        timer.cr2().write(|w| w.set_mms(Mms::Update));
        let samples = Self {
            converter,
            ring: Some(ring),
            values,
            count,
            millihertz: round.millihertz(),
            at: 0,
            unread: 0,
            looked: Instant::now(),
            _pins: pins,
            _claim: claim,
        };
        adc.cr().modify(|w| w.set_adstart(true));
        timer.cr1().write(|w| w.set_cen(true));
        Ok(samples)
    }

    /// Where DMA writes next.
    fn place() -> usize {
        (RING - pac::DMA2.ch(CHANNEL).ndtr().read().0 as usize) % RING
    }

    /// How many are there that nobody read. The clock says whether the ring went round meanwhile. None is that it ran over
    /// some.
    fn come(&mut self) -> Option<usize> {
        let now = Instant::now();
        let passed = (now - self.looked).as_micros() * self.millihertz / 1_000_000_000;
        if self.unread as u64 + passed > MOST {
            return None;
        }
        self.unread = (Self::place() + RING - self.at) % RING;
        self.looked = now;
        Some(self.unread)
    }

    /// Whether there is something to read: enough of it, or anything for one who waited long enough.
    pub fn is_due(&mut self, is_late: bool) -> bool {
        let enough = if is_late { self.count } else { 128 };
        self.come().is_none_or(|come| come >= enough)
    }

    /// Whole rounds of the pins, in millivolts. None is that some were lost, and that it goes on from now.
    pub fn read(&mut self, into: &mut [u16]) -> Option<usize> {
        let Some(come) = self.come() else {
            // Where one of the first pin is.
            let place = Self::place();
            self.at = place / self.count * self.count;
            (self.unread, self.looked) = (place - self.at, Instant::now());
            return None;
        };
        let count = come.min(into.len()) / self.count * self.count;
        let scale = self.converter.scale();
        for (after, value) in into.iter_mut().take(count).enumerate() {
            // SAFETY: it is in the ring, which DMA writes and nobody else, one whole value at a time.
            *value = scale.millivolts(unsafe { self.values.add((self.at + after) % RING).read_volatile() });
        }
        self.at = (self.at + count) % RING;
        self.unread -= count;
        Some(count)
    }
}

impl<M> Drop for Samples<'_, M> {
    fn drop(&mut self) {
        rcc::disable::<TIM1>();
        stop(pac::DMA2, [CHANNEL]);
        self.ring = None;
    }
}
