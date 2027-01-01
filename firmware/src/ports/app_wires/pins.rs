// SPDX-License-Identifier: GPL-3.0-only

//! The pins one by one.

use core::{alloc::Layout, future::poll_fn};

use cortex_m::peripheral::DWT;
use embassy_futures::yield_now;
use embassy_stm32::gpio;
use embassy_time::Timer;
use oxiflipper_edges::{Is, Row as Bytes};
use oxiflipper_header::{Duty, Scale, nearest};
use oxiflipper_kit::{Ban, BitShape, Drive, Lasts, PULSES, Pull, Shift};

use super::*;
use crate::{
    arena::Block,
    header::{
        clock_out::ClockOut,
        converter::Converter,
        heard::Hears,
        pulses::Beats,
        row::{OnPin, RING_BYTES, go_together},
        samples::{self, Samples},
    },
};

/// A pin of the app, and what it is for.
pub struct Own {
    pub does: Does,
    pub loan: Loan,
}

pub enum Does {
    /// With what makes pulses of it, for an app that wants those and not the edges.
    Hears(Hears<'static>, Option<Hearing>),
    Drives(Drives),
    /// A timer drives it.
    Beats(Beats<'static>, Drive),
    #[allow(dead_code, reason = "the clock runs until this is dropped")]
    Clock(ClockOut<'static>, Drive),
    /// It is an input for a chip that is read with the clock of the app.
    #[allow(dead_code, reason = "the pin is an input until this is dropped")]
    Reads(Loose<'static>),
    /// The converter has it.
    Sampled,
    /// It changes from one to another, which nobody sees.
    Nothing,
}

pub struct Drives {
    wire: Loose<'static>,
    how: Drive,
    /// This one is always what the pin is not.
    other: Option<KitPin>,
    /// Somebody else talks on it, until the app does again.
    is_let_go: bool,
}

pub struct Playing {
    pub row: OnPin<'static, Block<'static>>,
    pub pin: KitPin,
    is_held: bool,
}

/// Pulses or bits that come in pieces, for one pin.
pub struct Gather {
    pin: KitPin,
    is: Is,
    block: Block<'static>,
    length: usize,
}

pub struct Sampling {
    samples: Samples<'static, Block<'static>>,
    first: KitPin,
    told: Instant,
    pub loan: Loan,
}

/// As much as one stretch of [`AppWires::shift`] takes from others, in beats of the core: 0.25 ms.
const STRETCH: u32 = 64 * 250;
/// Half a clock that is longer than this, in microseconds, is left to the clock of the tasks.
const LONG: u32 = 100;
const MICROSECOND: u32 = 64;
/// The longest that one call of [`AppWires::shift`] may take. The app hears of no key meanwhile.
const LONGEST_SHIFT: Duration = Duration::from_secs(3);
/// A row that goes out again and again is written out until it is about as long, in bytes. To begin anew takes time, and
/// the timer does not wait.
const WRITTEN_OUT: usize = 1024;
const NEEDS_KEY: Refusal = Refusal::NotAllowed(Ban::Key);

/// The parts that a pin comes with. The line that RX and A7 share comes apart, and those of the bench with that.
fn parts(pin: Wire) -> Parts {
    let line = pin.line().filter(|line| matches!(line, 0 | 1 | 4)).map_or(Parts::NOTHING, Parts::line);
    let timer = if pin == Wire::A4 { Parts::LOW_POWER_TIMER_2 } else { Parts::NOTHING };
    Parts::pin(pin).and(line).and(timer)
}

/// Whether the line of the pin is one that only who has the bench gets.
const fn bench_line(pin: Wire) -> bool {
    matches!(pin.line(), Some(2 | 14))
}

const fn pull(pull: Pull) -> gpio::Pull {
    match pull {
        Pull::None => gpio::Pull::None,
        Pull::Up => gpio::Pull::Up,
        Pull::Down => gpio::Pull::Down,
    }
}

const fn not(level: Level) -> Level {
    match level {
        Level::Low => Level::High,
        Level::High => Level::Low,
    }
}

impl Own {
    /// Whether it has to be looked at again and again, and often.
    pub fn looks(&self) -> Option<bool> {
        match &self.does {
            Does::Hears(hears, hearing) if hears.needs_looks() => Some(hearing.is_some()),
            _ => None,
        }
    }
}

impl Drives {
    fn new(wire: Loose<'static>, how: Drive, level: Level) -> Self {
        let mut drives = Self { wire, how, other: None, is_let_go: false };
        drives.begin(level);
        drives
    }

    fn begin(&mut self, level: Level) {
        self.is_let_go = false;
        match self.how {
            Drive::Both => self.wire.drive(level),
            Drive::OpenDrain(with) => self.wire.drive_open(level, pull(with)),
        }
    }

    fn set(&mut self, level: Level) {
        if self.is_let_go { self.begin(level) } else { self.wire.set(level) }
    }

    fn let_go(&mut self) {
        self.is_let_go = true;
        self.wire.hear(if let Drive::OpenDrain(with) = self.how { pull(with) } else { gpio::Pull::None });
    }
}

impl Gather {
    /// Whether this is the next piece of the same.
    pub fn goes_on_with(&self, wired: &Wired<'_>) -> bool {
        match (self.is, wired) {
            (Is::Pulses, Wired::Pulses { pin, .. }) | (Is::Bits { .. }, Wired::Bits { pin, .. }) => *pin == self.pin,
            _ => false,
        }
    }

    fn add(&mut self, bytes: &[u8]) -> Result<(), Refusal> {
        let end = self.length + bytes.len();
        let room = self.block.bytes().len();
        if end > room {
            // Twice as much each time, for as long as the arena has it.
            let mut larger = block(self.block.arena(), (room * 2).max(end))?;
            larger.bytes()[..self.length].copy_from_slice(&self.block.bytes()[..self.length]);
            self.block = larger;
        }
        self.block.bytes()[self.length..end].copy_from_slice(bytes);
        self.length = end;
        Ok(())
    }
}

/// Where a word, or a value of DMA, can begin.
fn block(arena: &'static Arena, size: usize) -> Result<Block<'static>, Refusal> {
    let layout = Layout::from_size_align(size.max(4), 4).map_err(|_| Refusal::NotPossible)?;
    arena.block(layout).ok_or(Refusal::NotPossible)
}

impl AppWires {
    /// The pin is nobody's, or at rest again, and this is its loan.
    async fn take(&self, pin: KitPin) -> Result<Loan, Refusal> {
        let had = self.with(|state| {
            state.check(Parts::pin(wired(pin)), Part::Pins)?;
            Ok(state.take_pin(pin))
        })?;
        match had {
            Some(loan) => Ok(loan),
            None => self.lend(parts(wired(pin))).await,
        }
    }

    fn give(
        &self,
        pin: KitPin,
        loan: Loan,
        does: impl FnOnce(&mut State, &Loan) -> Result<Does, Refusal>,
    ) -> Result<(), Refusal> {
        self.with(|state| {
            let does = does(state, &loan)?;
            state.pins[pin as usize] = Some(Own { does, loan });
            Ok(())
        })
    }

    fn wire(&self, state: &mut State, loan: &Loan, pin: KitPin) -> Result<Loose<'static>, Refusal> {
        let pin = wired(pin);
        self.header(state, loan, Parts::pin(pin))?.pin(pin).map_err(refused)
    }

    pub(super) async fn listen(&self, pin: KitPin, with: Pull, silence: Option<u32>) -> Result<(), Refusal> {
        let loan = self.take(pin).await?;
        let line = self.line(pin).await;
        self.give(pin, loan, |state, loan| {
            let mut wire = self.wire(state, loan, pin)?;
            wire.hear(pull(with));
            self.hear(state, loan, line, wire, silence)
        })
    }

    pub(super) async fn ask(&self, pin: KitPin, low: u32, silence: u32) -> Result<(), Refusal> {
        let loan = self.take(pin).await?;
        let line = self.line(pin).await;
        let mut wire = self.with(|state| self.wire(state, &loan, pin))?;
        wire.drive_open(Level::Low, gpio::Pull::Up);
        let wait = async {
            if low > LONG {
                Timer::after_micros(low.into()).await;
            } else {
                cortex_m::asm::delay(low * MICROSECOND);
            }
        };
        unless_lost(&loan, pin!(wait)).await.ok_or(OTHER)?;
        self.give(pin, loan, |state, loan| {
            wire.set(Level::High);
            // The wire needs a moment to get there, and that is no pulse of the sensor.
            let start = DWT::cycle_count();
            while !is_high(wire.pin()) && DWT::cycle_count().wrapping_sub(start) < 5 * MICROSECOND {}
            self.hear(state, loan, line, wire, Some(silence))
        })
    }

    /// The line that A7 shares with RX, when the pin is one of them and nobody has it.
    async fn line(&self, pin: KitPin) -> Option<Loan> {
        let is_free = wired(pin).line() == Some(7) && self.with(|state| state.line_7.is_none());
        if is_free { self.lend(Parts::line(7)).await.ok() } else { None }
    }

    /// The pin is an input already.
    fn hear(
        &self,
        state: &mut State,
        loan: &Loan,
        line: Option<Loan>,
        wire: Loose<'static>,
        silence: Option<u32>,
    ) -> Result<Does, Refusal> {
        let pin = wire.pin();
        let is_used = |own: &Own| matches!(&own.does, Does::Hears(hears, _) if hears.pin().pin().line() == pin.line() && !hears.needs_looks());
        let has_line = match pin.line() {
            None => false,
            Some(7) => line.is_some(),
            Some(_) => !bench_line(pin) || !state.pins.iter().flatten().any(is_used),
        };
        if !has_line || bench_line(pin) {
            state.take_bench(self.shared)?;
        }
        if !has_line && state.looks.is_none() {
            state.looks = Some(Looks::new(&state.header(loan)).map_err(refused)?);
        }
        if !state.pins.iter().flatten().any(|own| matches!(own.does, Does::Hears(..))) {
            heard::clear();
        }
        let header = state.header(line.as_ref().unwrap_or(loan));
        let hears = Hears::new(&header, wire, has_line).map_err(refused)?;
        if line.is_some() {
            state.line_7 = line;
        }
        let hearing = silence.map(|silence| Hearing::new(is_high(pin), edges::now(), silence));
        Ok(Does::Hears(hears, hearing))
    }

    pub(super) async fn drive(&self, pin: KitPin, how: Drive, level: Level) -> Result<(), Refusal> {
        // One that drives already changes without a rest in between.
        let was_driven = self.with(|state| {
            state.end_row(pin);
            state.part(pin);
            let Some(Own { does: Does::Drives(drives), .. }) = &mut state.pins[pin as usize] else { return false };
            drives.how = how;
            drives.begin(level);
            true
        });
        if was_driven {
            return Ok(());
        }
        let loan = self.take(pin).await?;
        self.give(pin, loan, |state, loan| Ok(Does::Drives(Drives::new(self.wire(state, loan, pin)?, how, level))))
    }

    pub(super) fn pulses(
        &self,
        pin: KitPin,
        pulses: oxiflipper_calls::Row<'_, Pulse>,
        lasts: Lasts,
        goes_on: bool,
    ) -> Result<(), Refusal> {
        let mut bytes = [0; 512];
        let mut length = 0;
        // One that takes no time is none.
        for (place, pulse) in bytes.as_chunks_mut().0.iter_mut().zip(pulses.values().filter(|pulse| pulse.length() > 0))
        {
            *place = Bytes::bytes_of(pulse);
            length += 4;
        }
        self.gather(pin, Is::Pulses, &bytes[..length], goes_on, lasts)
    }

    pub(super) fn bits(&self, pin: KitPin, shape: BitShape, bytes: &[u8], goes_on: bool) -> Result<(), Refusal> {
        let is = Is::bits(shape.zero, shape.one).ok_or(Refusal::NotPossible)?;
        self.gather(pin, is, bytes, goes_on, Lasts::Once)
    }

    fn gather(&self, pin: KitPin, is: Is, bytes: &[u8], goes_on: bool, lasts: Lasts) -> Result<(), Refusal> {
        self.with(|state| {
            let mut gather = match state.gather.take() {
                Some(gather) if gather.is == is => gather,
                _ => {
                    state.driven(pin)?;
                    let room = if goes_on { bytes.len() * 4 } else { bytes.len() };
                    Gather { pin, is, block: block(self.arena, room)?, length: 0 }
                }
            };
            gather.add(bytes)?;
            if is == Is::Pulses && gather.length > PULSES * 4 {
                return Err(Refusal::NotPossible);
            }
            if goes_on {
                state.gather = Some(gather);
                return Ok(());
            }
            self.play(state, gather, lasts)
        })
    }

    fn play(&self, state: &mut State, gather: Gather, lasts: Lasts) -> Result<(), Refusal> {
        let Gather { pin, is, block: mut data, mut length } = gather;
        let other = state.driven(pin)?.other;
        if other.is_some_and(|other| !go_together(wired(pin), wired(other))) {
            return Err(Refusal::NotPossible);
        }
        state.end_row(pin);
        if state.row.is_some() {
            return Err(Refusal::InUse(By::App(Part::Pins)));
        }
        state.over &= !bit(pin);
        if length == 0 {
            state.over |= bit(pin);
            return Ok(());
        }
        let mut times = match lasts {
            Lasts::Once => Some(1),
            Lasts::Times(times) => Some(times.max(1)),
            Lasts::WhileHeld | Lasts::UntilStopped => None,
        };
        let mut from = 0;
        let copies = WRITTEN_OUT.div_ceil(length).min(times.unwrap_or(u16::MAX).into());
        if copies > 1 {
            let mut longer = block(self.arena, copies * length)?;
            for place in longer.bytes()[..copies * length].chunks_exact_mut(length) {
                place.copy_from_slice(&data.bytes()[..length]);
            }
            // The first time it leaves out as many as there are too many of all.
            if let Some(times) = &mut times {
                let rounds = usize::from(*times).div_ceil(copies);
                from = (rounds * copies - usize::from(*times)) * length / 4;
                *times = rounds as u16;
            }
            (data, length) = (longer, copies * length);
        }
        state.take_bench(self.shared)?;
        let Some(own) = &state.pins[pin as usize] else { return Err(NEEDS_KEY) };
        let pins = (wired(pin), other.map(wired));
        let ring = block(self.arena, RING_BYTES)?;
        let more = times.map(|times| times - 1);
        let row = OnPin::new(&state.header(&own.loan), pins, (data, length, from), ring, is, more).map_err(refused)?;
        state.row = Some(Playing { row, pin, is_held: lasts == Lasts::WhileHeld });
        Ok(())
    }

    pub(super) async fn wave(&self, pin: KitPin, hertz: u32, duty: u32) -> Result<u32, Refusal> {
        let duty = Duty::millionths(duty).ok_or(Refusal::NotPossible)?;
        let (source, divider) = nearest(hertz);
        let wire = wired(pin);
        // One that has a wave gets another without a rest in between. The timer of A7 is the one of the converter too.
        let how = self.with(|state| {
            if pin == KitPin::A7 && state.samples.is_some() {
                return Err(Refusal::InUse(By::App(Part::Pins)));
            }
            if let Some(Own { does: Does::Beats(beats, _), .. }) = &mut state.pins[pin as usize] {
                beats.change(hertz, duty).map_err(refused)?;
                return Ok(None);
            }
            if state.driven(pin)?.other.is_some() {
                return Err(Refusal::NotPossible);
            }
            if pin == KitPin::A7 {
                state.take_bench(self.shared)?;
            }
            state.end_row(pin);
            let Some(own) = &mut state.pins[pin as usize] else { return Err(NEEDS_KEY) };
            let Does::Drives(drives) = core::mem::replace(&mut own.does, Does::Nothing) else { return Err(NEEDS_KEY) };
            Ok(Some(drives.how))
        })?;
        if let Some(how) = how {
            let made = if wire == Wire::Tx {
                let header = self.with(|state| state.pins[pin as usize].as_ref().map(|own| state.header(&own.loan)));
                let header = header.ok_or(OTHER)?;
                ClockOut::new(&header, source, divider).await.map(|clock| Does::Clock(clock, how))
            } else {
                self.with(|state| {
                    let own = state.pins[pin as usize].as_ref().ok_or(header::Refusal::InUse)?;
                    Beats::new(&state.header(&own.loan), wire, hertz, duty).map(|beats| Does::Beats(beats, how))
                })
            };
            let does = match made {
                Ok(does) => does,
                Err(why) => {
                    // As it was before, but low.
                    let wire = self.with(|state| {
                        let own = state.pins[pin as usize].as_ref().ok_or(OTHER)?;
                        state.header(&own.loan).pin(wire).map_err(refused)
                    })?;
                    self.with(|state| state.change(pin, Does::Drives(Drives::new(wire, how, Level::Low))));
                    return Err(refused(why));
                }
            };
            self.with(|state| state.change(pin, does));
        }
        let millihertz = self.with(|state| match &state.pins[pin as usize] {
            Some(Own { does: Does::Beats(beats, _), .. }) => beats.now().millihertz(),
            _ => u64::from(source.hertz() / divider.by()) * 1_000,
        });
        Ok(((millihertz + 500) / 1_000).max(1) as u32)
    }

    pub(super) async fn millivolts(&self, pin: KitPin) -> Result<u16, Refusal> {
        let is_own = self.with(|state| {
            state.check(Parts::pin(wired(pin)), Part::Pins)?;
            if state.samples.is_some() {
                return Err(Refusal::InUse(By::App(Part::Pins)));
            }
            Ok(state.pins[pin as usize].is_some())
        })?;
        let channel = wired(pin).channel().ok_or(Refusal::NotPossible)?;
        let (mut converter, loan) = self.converter().await?;
        let value = if is_own {
            // It goes on with what it does.
            poll_fn(|context| converter.poll_channel(context, channel)).await
        } else {
            let own = self.lend(Parts::pin(wired(pin))).await?;
            let mut wire = own.pin(wired(pin)).map_err(refused)?;
            converter.read(&mut wire).await.map_err(refused)?
        };
        let millivolts = converter.scale().millivolts(value);
        self.with(|state| state.converter = Some((converter, loan)));
        Ok(millivolts)
    }

    async fn converter(&self) -> Result<(Converter<'static>, Loan), Refusal> {
        if let Some(there) = self.with(|state| state.converter.take()) {
            return Ok(there);
        }
        let loan = self.lend(Parts::CONVERTER).await?;
        let converter = Converter::new(&loan, Scale::Wide).await.map_err(refused)?;
        Ok((converter, loan))
    }

    pub(super) async fn sample(&self, pins: oxiflipper_calls::Row<'_, KitPin>, hertz: u32) -> Result<(), Refusal> {
        let mut loans = [const { None }; samples::PINS];
        if pins.len() > loans.len() || hertz > Samples::<Block<'static>>::FASTEST {
            return Err(Refusal::NotPossible);
        }
        let first = pins.values().next().ok_or(Refusal::NotPossible)?;
        for (at, pin) in pins.values().enumerate() {
            if pins.values().take(at).any(|before| before == pin) {
                return Err(Refusal::NotPossible);
            }
        }
        self.with(State::stop_samples);
        for (place, pin) in loans.iter_mut().zip(pins.values()) {
            *place = Some((pin, self.take(pin).await?));
        }
        // The timer of A7 says when to look.
        if self.with(|state| matches!(&state.pins[KitPin::A7 as usize], Some(Own { does: Does::Beats(..), .. }))) {
            return Err(Refusal::InUse(By::App(Part::Pins)));
        }
        let ring = block(self.arena, samples::BYTES)?;
        let (converter, loan) = self.converter().await?;
        self.with(|state| {
            state.take_bench(self.shared)?;
            let mut wires = [const { None }; samples::PINS];
            for (wire, (pin, loan)) in wires.iter_mut().zip(loans.iter().flatten()) {
                *wire = Some(state.header(loan).pin(wired(*pin)).map_err(refused)?);
            }
            let samples = Samples::new(&state.header(&loan), converter, wires, hertz, ring).map_err(refused)?;
            state.samples = Some(Sampling { samples, first, told: Instant::now(), loan });
            for (pin, loan) in loans.into_iter().flatten() {
                state.pins[pin as usize] = Some(Own { does: Does::Sampled, loan });
            }
            Ok(())
        })
    }

    pub(super) async fn shift(
        &self,
        clock: KitPin,
        hertz: u32,
        steps: oxiflipper_calls::Row<'_, Shift>,
        to: &mut Writer<'_>,
    ) -> Result<(), Refusal> {
        let beats: u32 = steps.values().map(|step| u32::from(step.beats)).sum();
        if Duration::from_micros(u64::from(beats) * 1_000_000 / u64::from(hertz)) > LONGEST_SHIFT {
            return Err(Refusal::NotPossible);
        }
        self.with(|state| {
            let written = steps.values().flat_map(|step| step.write).flatten().map(|(pin, _)| pin);
            for pin in written.chain([clock]) {
                if state.driven(pin)?.other.is_some() {
                    return Err(Refusal::NotPossible);
                }
                state.end_row(pin);
            }
            Ok(())
        })?;
        for pin in steps.values().filter_map(|step| step.read) {
            let is_there = self.with(|state| {
                state.end_row(pin);
                state.check(Parts::pin(wired(pin)), Part::Pins).map(|()| state.pins[pin as usize].is_some())
            })?;
            if !is_there {
                let loan = self.take(pin).await?;
                self.give(pin, loan, |state, loan| {
                    let mut wire = self.wire(state, loan, pin)?;
                    wire.hear(gpio::Pull::None);
                    Ok(Does::Reads(wire))
                })?;
            }
        }
        // Rounded up, so that it is never faster.
        let half = Half::of(hertz);
        let mut stretch = DWT::cycle_count();
        for step in steps.values() {
            if let Some(pin) = step.read {
                self.with(|state| state.let_go(pin));
            }
            let mut word = 0;
            for beat in 0..step.beats {
                self.with(|state| {
                    state.put(clock, Level::Low)?;
                    for (pin, bits) in step.write.into_iter().flatten() {
                        state.put(pin, if bits >> beat & 1 == 1 { Level::High } else { Level::Low })?;
                    }
                    Ok(())
                })?;
                half.wait(&mut stretch).await;
                if let Some(pin) = step.read {
                    word |= u32::from(is_high(wired(pin))) << beat;
                }
                self.with(|state| state.put(clock, Level::High))?;
                half.wait(&mut stretch).await;
            }
            if step.read.is_some() {
                to.put(word);
            }
        }
        Ok(())
    }
}

/// Half of a clock that the core makes.
enum Half {
    /// In beats of the core.
    Short(u32),
    Long(Duration),
}

impl Half {
    fn of(hertz: u32) -> Self {
        let beats = (32 * 1_000_000_u32).div_ceil(hertz);
        if beats > LONG * MICROSECOND {
            Self::Long(Duration::from_micros(beats.div_ceil(MICROSECOND).into()))
        } else {
            Self::Short(beats)
        }
    }

    async fn wait(&self, stretch: &mut u32) {
        let start = DWT::cycle_count();
        match self {
            Self::Long(time) => {
                Timer::after(*time).await;
                *stretch = DWT::cycle_count();
            }
            Self::Short(beats) => {
                if start.wrapping_sub(*stretch) > STRETCH {
                    // A chip with a clock of its own does not mind how long one half of it is.
                    yield_now().await;
                    *stretch = DWT::cycle_count();
                }
                while DWT::cycle_count().wrapping_sub(start) < *beats {}
            }
        }
    }
}

impl State {
    /// The pin is at rest after this, and nothing has to do with it any more.
    fn take_pin(&mut self, pin: KitPin) -> Option<Loan> {
        if matches!(&self.pins[pin as usize], Some(Own { does: Does::Sampled, .. })) {
            // The converter cannot leave out one.
            self.stop_samples();
            return None;
        }
        self.end_row(pin);
        self.part(pin);
        let Own { does, loan } = self.pins[pin as usize].take()?;
        if matches!(&does, Does::Hears(hears, _) if !hears.needs_looks()) && wired(pin).line() == Some(7) {
            self.line_7 = None;
        }
        drop(does);
        (self.over, self.broken) = (self.over & !bit(pin), self.broken & !bit(pin));
        Some(loan)
    }

    pub(super) fn release(&mut self, pin: KitPin) {
        self.take_pin(pin);
    }

    fn change(&mut self, pin: KitPin, does: Does) {
        if let Some(own) = &mut self.pins[pin as usize] {
            own.does = does;
        }
    }

    /// A row on this pin, or on both of a pair, is over, and nobody is told.
    fn end_row(&mut self, pin: KitPin) {
        let pin = wired(pin);
        self.row.take_if(|playing| {
            let (one, other) = playing.row.pins();
            one == pin || other == Some(pin)
        });
    }

    /// The pin has no opposite any more, and is none.
    fn part(&mut self, pin: KitPin) {
        for own in self.pins.iter_mut().enumerate() {
            if let (at, Some(Own { does: Does::Drives(drives), .. })) = own
                && (at == pin as usize || drives.other == Some(pin))
            {
                drives.other = None;
            }
        }
    }

    fn first_of(&self, pin: KitPin) -> bool {
        let is = |own: &Own| matches!(&own.does, Does::Drives(drives) if drives.other == Some(pin));
        self.pins.iter().flatten().any(is)
    }

    /// One that the app drives by itself. A wave on it is over with this.
    fn driven(&mut self, pin: KitPin) -> Result<&mut Drives, Refusal> {
        if self.first_of(pin) {
            return Err(Refusal::NotPossible);
        }
        if let Some(Own { does: does @ (Does::Beats(..) | Does::Clock(..)), .. }) = &mut self.pins[pin as usize] {
            let (Does::Beats(_, how) | Does::Clock(_, how)) = core::mem::replace(does, Does::Nothing) else {
                return Err(NEEDS_KEY);
            };
            let Some(own) = &self.pins[pin as usize] else { return Err(NEEDS_KEY) };
            let wire = self.header(&own.loan).pin(wired(pin)).map_err(refused)?;
            self.change(pin, Does::Drives(Drives::new(wire, how, Level::Low)));
        }
        match &mut self.pins[pin as usize] {
            Some(Own { does: Does::Drives(drives), .. }) => Ok(drives),
            _ => Err(NEEDS_KEY),
        }
    }

    pub(super) fn level(&self, pin: KitPin) -> Result<signal::Level, Refusal> {
        match &self.pins[pin as usize] {
            Some(own) if !matches!(own.does, Does::Sampled) => Ok(of_chip(is_high(wired(pin)))),
            _ => Err(Refusal::NotPossible),
        }
    }

    pub(super) fn set(&mut self, pin: KitPin, level: Level) -> Result<(), Refusal> {
        self.driven(pin)?;
        self.end_row(pin);
        let drives = self.driven(pin)?;
        drives.set(level);
        if let Some(other) = drives.other
            && let Some(Own { does: Does::Drives(drives), .. }) = &mut self.pins[other as usize]
        {
            drives.set(not(level));
        }
        Ok(())
    }

    pub(super) fn oppose(&mut self, pin: KitPin, other: KitPin) -> Result<(), Refusal> {
        self.driven(pin)?;
        self.driven(other)?;
        for pin in [pin, other] {
            self.end_row(pin);
            self.part(pin);
        }
        let first = self.driven(pin)?;
        let level = first.wire.told();
        first.other = Some(other);
        if let Some(Own { does: Does::Drives(drives), .. }) = &mut self.pins[other as usize] {
            drives.set(not(level));
        }
        Ok(())
    }

    /// For [`AppWires::shift`], which looked at all of them before. Somebody may have taken them since.
    fn put(&mut self, pin: KitPin, level: Level) -> Result<(), Refusal> {
        match &mut self.pins[pin as usize] {
            Some(Own { does: Does::Drives(drives), .. }) => {
                drives.set(level);
                Ok(())
            }
            _ => Err(OTHER),
        }
    }

    fn let_go(&mut self, pin: KitPin) {
        if let Some(Own { does: Does::Drives(drives), .. }) = &mut self.pins[pin as usize] {
            drives.let_go();
        }
    }

    fn stop_samples(&mut self) {
        self.samples = None;
        for own in &mut self.pins {
            own.take_if(|own| matches!(own.does, Does::Sampled));
        }
    }

    pub(super) fn stop_pins(&mut self) {
        (self.gather, self.row) = (None, None);
        self.stop_samples();
        self.pins = [const { None }; KitPin::ALL.len()];
        self.line_7 = None;
        self.converter = None;
        (self.over, self.broken) = (0, 0);
    }

    /// Says whether there was one.
    pub(super) fn stop_driving(&mut self) -> bool {
        self.row = None;
        self.over = 0;
        let mut any = false;
        for own in &mut self.pins {
            let is_driven = |own: &mut Own| matches!(own.does, Does::Drives(_) | Does::Beats(..) | Does::Clock(..));
            any |= own.take_if(is_driven).is_some();
        }
        any
    }

    pub(super) fn key_up(&mut self) {
        if let Some(playing) = self.row.take_if(|playing| playing.is_held) {
            self.over |= bit(playing.pin);
            playing.row.cut();
        }
    }

    pub(super) fn edges(
        &mut self,
        context: &Context<'_>,
        room: &mut Room,
        soon: &mut Option<Instant>,
    ) -> Option<Fresh> {
        heard::wakes(context.waker());
        let now = edges::now();
        while let Some(edge) = heard::first() {
            let own = KitPin::ALL.get(edge.pin as usize).copied().zip(self.pins.get_mut(edge.pin as usize));
            let Some((pin, Some(Own { does: Does::Hears(hears, hearing), .. }))) = own else {
                heard::next();
                continue;
            };
            if !hears.has(&edge) {
                heard::next();
                continue;
            }
            let age = now.beats.wrapping_sub(edge.at) / MICROSECOND;
            let Some(hearing) = hearing else {
                heard::next();
                let at = (now.since(self.start) as u32).wrapping_sub(age);
                return Some(Fresh::Small(News::Pin(pin, of_chip(edge.is_high), at)));
            };
            // An edge that came after `now` has an age that goes round, and waits for the next look.
            let left = if edge.at.wrapping_sub(now.beats) < 1 << 31 {
                GATHER
            } else {
                GATHER - Duration::from_micros(age.into()).min(GATHER)
            };
            let is_silent = hearing.silent_in(now) == Some(0);
            if left > Duration::from_ticks(0) && !heard::is_due() && !is_silent {
                sooner(soon, Instant::now() + left);
                return None;
            }
            let mut pulses = [Pulse::low(0); 128];
            let mut count = 0;
            // One edge ends two at most, when another one was too short to be seen.
            while count + 2 <= pulses.len()
                && let Some(edge) = heard::first()
                && hears.has(&edge)
            {
                heard::next();
                hearing.edge(edge.is_high, now.back_at(edge.at), |is_high, length| {
                    if let Some(place) = pulses.get_mut(count) {
                        *place = Pulse::new(of_chip(is_high), length);
                        count += 1;
                    }
                });
            }
            if count > 0 {
                *room = Room::Pulses(pulses);
                return Some(Fresh::Pulses(pin, count));
            }
        }
        // Only now all that came before the gap was told.
        for (pin, own) in KitPin::ALL.into_iter().zip(&mut self.pins) {
            if let Some(Own { does: Does::Hears(hears, hearing), .. }) = own
                && hears.has_lost()
            {
                hears.go_on();
                if let Some(hearing) = hearing {
                    hearing.begin_anew(is_high(wired(pin)), edges::now());
                }
                return Some(Fresh::Small(News::Broken(Part::Pins, pin.number())));
            }
        }
        None
    }

    pub(super) fn silence(&mut self, soon: &mut Option<Instant>) -> Option<Fresh> {
        let now = edges::now();
        // An edge that waits may be the end of it.
        let next = heard::first().map(|edge| edge.pin);
        for (pin, own) in KitPin::ALL.into_iter().zip(&mut self.pins) {
            let Some(Own { does: Does::Hears(_, Some(hearing)), .. }) = own else { continue };
            match hearing.silent_in(now) {
                Some(0) if next.is_none() => {
                    hearing.told();
                    return Some(Fresh::Small(News::PinSilence(pin)));
                }
                Some(left) => sooner(soon, Instant::now() + Duration::from_micros(left.max(100))),
                None => {}
            }
        }
        None
    }

    pub(super) fn sampled(&mut self, room: &mut Room, soon: &mut Option<Instant>) -> Option<Fresh> {
        let Sampling { samples, first, told, .. } = self.samples.as_mut()?;
        let now = Instant::now();
        if !samples.is_due(now > *told + 4 * GATHER) {
            sooner(soon, now + GATHER);
            return None;
        }
        *told = now;
        let mut values = [0; 256];
        let Some(count) = samples.read(&mut values) else {
            return Some(Fresh::Small(News::Broken(Part::Pins, first.number())));
        };
        *room = Room::Samples(values);
        Some(Fresh::Samples(count))
    }
}
