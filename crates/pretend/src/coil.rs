// SPDX-License-Identifier: GPL-3.0-only

use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;
use std::task::{Context, Poll};

use oxiflipper_ports::{self as ports, Clock as _, Heard, Late, WakerSlot};
use oxiflipper_signal::{Carrier, Pulse};

use crate::Clock;

/// The 125 kHz antenna of a pretend device. A test puts a card in front of it, reads back the gaps that were written,
/// sees what the device loads as a card, and turns a reader's field on and off.
///
/// What the device writes and loads goes out at the pace of the clock. A card has no clock but the field of a reader, so
/// without a reader nothing of it goes out and the device waits.
///
/// It keeps no model of a real T5577 or EM4305. What a write turns into is for the test to decode, with the real
/// protocol, and then to [`present`](Coil::present) for the read-back. So the pretend side knows no protocol, as a
/// driver does not.
#[derive(Clone)]
pub struct Coil(Rc<RefCell<Antenna>>);

struct Antenna {
    clock: Clock,
    mode: Mode,
    /// What a card near the antenna loads into the field, for whoever captures it.
    heard: VecDeque<Waiting>,
    writes: Vec<(Carrier, Outgoing)>,
    /// What the device loaded the last time that it was a card.
    loaded: Outgoing,
    /// A reader's field is near.
    reader: bool,
    /// How many more pulses go out before a write or a load runs dry.
    late_after: Option<usize>,
    taker: WakerSlot,
    sensor: WakerSlot,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Idle,
    Reading(Carrier),
    Writing(Carrier),
    Loading,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Waiting {
    Pulse(Pulse),
    Silence,
    Lost,
}

/// One write, from the moment when the field went on for it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Write {
    pub field: Carrier,
    /// High for the field on and low for a gap.
    pub gaps: Vec<Pulse>,
}

/// Pulses that go out one after the other. The times are in microseconds.
#[derive(Default)]
struct Outgoing {
    pulses: Vec<Pulse>,
    /// How long all of them take.
    given: u64,
    /// How much of that is over.
    gone: u64,
    /// When that was looked at.
    seen_at: u64,
}

impl Outgoing {
    fn new(now: u64) -> Self {
        Self { seen_at: now, ..Self::default() }
    }

    /// The time went on until now, and what goes out with it, unless nothing carries it.
    fn pass(&mut self, now: u64, is_carried: bool) {
        if is_carried {
            self.gone += now - self.seen_at;
        }
        self.seen_at = now;
    }

    fn push(&mut self, pulses: &[Pulse]) {
        self.pulses.extend_from_slice(pulses);
        self.given += pulses.iter().map(|pulse| u64::from(pulse.length())).sum::<u64>();
    }

    fn is_dry(&self) -> bool {
        !self.pulses.is_empty() && self.gone > self.given
    }

    /// How many pulses are not out yet, at most as many as the coil takes ahead.
    fn ahead(&self) -> usize {
        let mut end = self.given;
        let mut count = 0;
        for pulse in self.pulses.iter().rev().take(Coil::AHEAD) {
            if end <= self.gone {
                break;
            }
            end -= u64::from(pulse.length());
            count += 1;
        }
        count
    }

    /// How long it takes until only so many pulses are left.
    fn time_until(&self, left: usize) -> u64 {
        let last: u64 = self.pulses.iter().rev().take(left).map(|pulse| u64::from(pulse.length())).sum();
        (self.given - last).saturating_sub(self.gone)
    }

    /// Those that are out, the last one with only the part of it that is.
    fn sent(&self) -> Vec<Pulse> {
        let mut left = self.gone;
        let sent = self.pulses.iter().map_while(|pulse| {
            let part = u32::try_from(left).map_or(pulse.length(), |left| left.min(pulse.length()));
            left -= u64::from(part);
            (part > 0).then(|| Pulse::new(pulse.level(), part))
        });
        sent.collect()
    }
}

impl Coil {
    /// How many pulses wait for whoever is slow. After that they are lost, as in a driver.
    pub const ROOM: usize = 256;
    /// How many pulses it takes ahead of the one that goes out.
    pub const AHEAD: usize = 256;

    pub(crate) fn new(clock: Clock) -> Self {
        Self(Rc::new(RefCell::new(Antenna {
            clock,
            mode: Mode::Idle,
            heard: VecDeque::new(),
            writes: Vec::new(),
            loaded: Outgoing::default(),
            reader: false,
            late_after: None,
            taker: WakerSlot::new(),
            sensor: WakerSlot::new(),
        })))
    }

    /// Whether the field is on: a read, a write, or being a card.
    pub fn is_energized(&self) -> bool {
        self.0.borrow().mode != Mode::Idle
    }

    /// The field that a card near it is in, while the device listens.
    pub fn listens_in(&self) -> Option<Carrier> {
        if let Mode::Reading(field) = self.0.borrow().mode { Some(field) } else { None }
    }

    pub fn is_writing(&self) -> bool {
        matches!(self.0.borrow().mode, Mode::Writing(_))
    }

    /// Whether it is a card for a reader.
    pub fn is_loading(&self) -> bool {
        self.0.borrow().mode == Mode::Loading
    }

    /// What a card near the antenna loads into the field, as a steady stream. Nobody hears it unless the device reads.
    /// A real card has no gaps between its pulses, so none is put in: a gap in the field is told with
    /// [`present_silence`](Coil::present_silence).
    pub fn present(&self, pulses: impl IntoIterator<Item = Pulse>) {
        for pulse in pulses {
            self.hear(Waiting::Pulse(pulse));
        }
    }

    /// The card was taken away: a long nothing.
    pub fn present_silence(&self) {
        self.hear(Waiting::Silence);
    }

    /// Some pulses came faster than they were taken.
    pub fn lose(&self) {
        self.hear(Waiting::Lost);
    }

    fn hear(&self, new: Waiting) {
        let mut antenna = self.0.borrow_mut();
        if matches!(antenna.mode, Mode::Reading(_)) {
            antenna.put(new);
        }
    }

    /// Every write until now, with the gaps of it that are out.
    pub fn writes(&self) -> Vec<Write> {
        let mut antenna = self.0.borrow_mut();
        antenna.pass();
        antenna.writes.iter().map(|(field, gaps)| Write { field: *field, gaps: gaps.sent() }).collect()
    }

    /// What the device loaded into the field the last time that it was a card.
    pub fn loaded(&self) -> Vec<Pulse> {
        let mut antenna = self.0.borrow_mut();
        antenna.pass();
        antenna.loaded.sent()
    }

    /// A reader holds its field near the antenna, or takes it away.
    pub fn set_reader(&self, is_near: bool) {
        let mut antenna = self.0.borrow_mut();
        antenna.pass();
        antenna.reader = is_near;
        antenna.sensor.wake();
    }

    /// A write or a load runs dry after so many more pulses, as if the processor had been held up.
    pub fn be_late_after(&self, pulses: usize) {
        self.0.borrow_mut().late_after = Some(pulses);
    }
}

impl Antenna {
    fn put(&mut self, new: Waiting) {
        match self.heard.back() {
            Some(Waiting::Lost) if self.heard.len() > Coil::ROOM => return,
            Some(last) if *last == new && new == Waiting::Silence => return,
            _ if self.heard.len() >= Coil::ROOM => self.heard.push_back(Waiting::Lost),
            _ => self.heard.push_back(new),
        }
        self.taker.wake();
    }

    fn now(&self) -> u64 {
        self.clock.time() * 1000
    }

    fn outgoing(&mut self) -> Option<&mut Outgoing> {
        match self.mode {
            Mode::Writing(_) => self.writes.last_mut().map(|(_, gaps)| gaps),
            Mode::Loading => Some(&mut self.loaded),
            Mode::Idle | Mode::Reading(_) => None,
        }
    }

    fn pass(&mut self) {
        let now = self.now();
        let is_carried = self.mode != Mode::Loading || self.reader;
        if let Some(outgoing) = self.outgoing() {
            outgoing.pass(now, is_carried);
        }
    }

    /// Takes the pulses of a write or a load as there is room for them, and says whether it ran dry.
    fn poll_take(&mut self, cx: &mut Context<'_>, pulses: &[Pulse]) -> Poll<Result<usize, Late>> {
        self.pass();
        let late_after = self.late_after;
        let outgoing = self.outgoing().expect("it writes or loads");
        if late_after == Some(0) || outgoing.is_dry() {
            outgoing.gone = outgoing.gone.min(outgoing.given);
            self.late_after = None;
            return Poll::Ready(Err(Late));
        }
        let room = Coil::AHEAD - outgoing.ahead();
        if room == 0 {
            let time = outgoing.time_until(Coil::AHEAD / 2);
            if self.mode == Mode::Loading {
                self.sensor.register(cx.waker());
            }
            if self.mode != Mode::Loading || self.reader {
                let _ = self.clock.poll_until(cx, (self.now() + time).div_ceil(1000));
            }
            return Poll::Pending;
        }
        let count = pulses.len().min(room).min(late_after.unwrap_or(usize::MAX));
        outgoing.push(&pulses[..count]);
        self.late_after = late_after.map(|left| left - count);
        Poll::Ready(Ok(count))
    }

    fn begin(&mut self, mode: Mode) {
        assert!(self.mode == Mode::Idle, "the antenna does two things at once");
        self.mode = mode;
    }

    /// What is not out by now never goes.
    fn end(&mut self) {
        self.pass();
        if let Some(outgoing) = self.outgoing() {
            outgoing.pulses = outgoing.sent();
        }
        self.mode = Mode::Idle;
        self.heard.clear();
    }
}

impl ports::Coil for Coil {
    fn listen(&mut self, field: Carrier) {
        self.0.borrow_mut().begin(Mode::Reading(field));
    }

    fn poll_hear(&mut self, cx: &mut Context<'_>, into: &mut [Pulse]) -> Poll<Heard> {
        let mut antenna = self.0.borrow_mut();
        assert!(matches!(antenna.mode, Mode::Reading(_)), "nobody told it to read");
        match antenna.heard.front() {
            None => {
                antenna.taker.register(cx.waker());
                Poll::Pending
            }
            Some(Waiting::Pulse(_)) => {
                let mut count = 0;
                while let (Some(Waiting::Pulse(pulse)), Some(place)) = (antenna.heard.front(), into.get_mut(count)) {
                    *place = *pulse;
                    count += 1;
                    antenna.heard.pop_front();
                }
                Poll::Ready(Heard::Pulses(count))
            }
            Some(other) => {
                let heard = if *other == Waiting::Lost { Heard::Lost } else { Heard::Silence };
                antenna.heard.pop_front();
                Poll::Ready(heard)
            }
        }
    }

    fn start_write(&mut self, field: Carrier) {
        let mut antenna = self.0.borrow_mut();
        antenna.begin(Mode::Writing(field));
        let gaps = Outgoing::new(antenna.now());
        antenna.writes.push((field, gaps));
    }

    fn poll_write(&mut self, cx: &mut Context<'_>, pulses: &[Pulse]) -> Poll<Result<usize, Late>> {
        let mut antenna = self.0.borrow_mut();
        assert!(matches!(antenna.mode, Mode::Writing(_)), "nobody started a write");
        antenna.poll_take(cx, pulses)
    }

    fn poll_written(&mut self, cx: &mut Context<'_>) -> Poll<Result<(), Late>> {
        let mut antenna = self.0.borrow_mut();
        assert!(matches!(antenna.mode, Mode::Writing(_)), "nobody started a write");
        antenna.pass();
        let time = antenna.outgoing().map_or(0, |gaps| gaps.time_until(0));
        antenna.clock.poll_until(cx, (antenna.now() + time).div_ceil(1000)).map(Ok)
    }

    fn read_on(&mut self) {
        let mut antenna = self.0.borrow_mut();
        let Mode::Writing(field) = antenna.mode else { panic!("it was not writing") };
        antenna.end();
        antenna.begin(Mode::Reading(field));
    }

    fn start_load(&mut self) {
        let mut antenna = self.0.borrow_mut();
        antenna.begin(Mode::Loading);
        antenna.loaded = Outgoing::new(antenna.now());
    }

    fn poll_load(&mut self, cx: &mut Context<'_>, pulses: &[Pulse]) -> Poll<Result<usize, Late>> {
        let mut antenna = self.0.borrow_mut();
        assert!(antenna.mode == Mode::Loading, "it is not a card");
        antenna.poll_take(cx, pulses)
    }

    fn poll_reader(&mut self, cx: &mut Context<'_>, known: bool) -> Poll<bool> {
        let antenna = self.0.borrow_mut();
        if antenna.reader != known {
            return Poll::Ready(antenna.reader);
        }
        antenna.sensor.register(cx.waker());
        Poll::Pending
    }

    fn rest(&mut self) {
        self.0.borrow_mut().end();
    }
}
