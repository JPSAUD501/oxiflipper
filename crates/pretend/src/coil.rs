// SPDX-License-Identifier: GPL-3.0-only

use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;
use std::task::{Context, Poll};

use oxiflipper_ports::{self as ports, Heard, Late, WakerSlot};
use oxiflipper_signal::{Carrier, Level, Pulse};

/// The 125 kHz antenna of a pretend device. A test puts a card in front of it, reads back the gaps that were written,
/// sees what the device loads as a card, and turns a reader's field on and off.
///
/// It keeps no model of a real T5577 or EM4305. What a write turns into is for the test to decode, with the real
/// protocol, and then to [`present`](Coil::present) for the read-back. So the pretend side knows no protocol, as a
/// driver does not.
#[derive(Clone, Default)]
pub struct Coil(Rc<RefCell<Antenna>>);

#[derive(Default)]
struct Antenna {
    mode: Mode,
    /// How long a silence has to be, while something is captured. The field of a read, so that a read is energized.
    field: Option<Carrier>,
    /// What a card near the antenna loads into the field, for whoever captures it.
    heard: VecDeque<Waiting>,
    /// The gaps of a write, in the order in which they went out.
    written: Vec<Pulse>,
    /// What the device loads while it is a card.
    loaded: Vec<Pulse>,
    /// A reader's field is near.
    reader: bool,
    /// How many more pulses go out before a write or a load runs dry.
    late_after: Option<usize>,
    taker: WakerSlot,
    sensor: WakerSlot,
}

#[derive(Clone, Copy, PartialEq, Eq, Default)]
enum Mode {
    #[default]
    Idle,
    Reading,
    Writing,
    Loading,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Waiting {
    Pulse(Pulse),
    Silence,
    Lost,
}

impl Coil {
    /// How many pulses wait for whoever is slow. After that they are lost, as in a driver.
    pub const ROOM: usize = 256;

    pub(crate) fn new() -> Self {
        Self::default()
    }

    /// Whether the field is on: a read, a write, or being a card.
    pub fn is_energized(&self) -> bool {
        self.0.borrow().mode != Mode::Idle
    }

    /// What a card near the antenna loads into the field. Nobody hears it unless the device reads.
    pub fn present(&self, pulses: impl IntoIterator<Item = Pulse>) {
        let mut antenna = self.0.borrow_mut();
        if antenna.mode != Mode::Reading {
            return;
        }
        let silence = antenna.field.map_or(0, |_| 1);
        for pulse in pulses {
            if pulse.level() == Level::Low && pulse.length() >= silence.max(1) {
                antenna.put(Waiting::Silence);
            }
            antenna.put(Waiting::Pulse(pulse));
        }
    }

    /// The card was taken away: a long nothing.
    pub fn present_silence(&self) {
        let mut antenna = self.0.borrow_mut();
        if antenna.mode == Mode::Reading {
            antenna.put(Waiting::Silence);
        }
    }

    /// Some pulses came faster than they were taken.
    pub fn lose(&self) {
        let mut antenna = self.0.borrow_mut();
        if antenna.mode == Mode::Reading {
            antenna.put(Waiting::Lost);
        }
    }

    /// The gaps of the write so far, high for the field on and low for a gap.
    pub fn written(&self) -> Vec<Pulse> {
        self.0.borrow().written.clone()
    }

    /// What the device loaded into the field while it was a card.
    pub fn loaded(&self) -> Vec<Pulse> {
        self.0.borrow().loaded.clone()
    }

    /// A reader holds its field near the antenna, or takes it away.
    pub fn set_reader(&self, is_near: bool) {
        let mut antenna = self.0.borrow_mut();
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

    /// Takes the pulses of a write or a load, and says whether it ran dry.
    fn take(&mut self, into: &mut Vec<Pulse>, pulses: &[Pulse]) -> Result<usize, Late> {
        if self.late_after == Some(0) {
            self.late_after = None;
            return Err(Late);
        }
        let count = pulses.len().min(self.late_after.unwrap_or(usize::MAX));
        into.extend_from_slice(&pulses[..count]);
        self.late_after = self.late_after.map(|left| left - count);
        Ok(count)
    }
}

impl ports::Coil for Coil {
    fn listen(&mut self, field: Carrier) {
        let mut antenna = self.0.borrow_mut();
        assert!(antenna.mode == Mode::Idle, "the antenna does two things at once");
        antenna.mode = Mode::Reading;
        antenna.field = Some(field);
    }

    fn poll_hear(&mut self, cx: &mut Context<'_>, into: &mut [Pulse]) -> Poll<Heard> {
        let mut antenna = self.0.borrow_mut();
        assert!(antenna.mode == Mode::Reading, "nobody told it to read");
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
        assert!(antenna.mode == Mode::Idle, "the antenna does two things at once");
        antenna.mode = Mode::Writing;
        antenna.field = Some(field);
    }

    fn poll_write(&mut self, _cx: &mut Context<'_>, pulses: &[Pulse]) -> Poll<Result<usize, Late>> {
        let mut antenna = self.0.borrow_mut();
        assert!(antenna.mode == Mode::Writing, "nobody started a write");
        let taken = antenna.take_write(pulses);
        Poll::Ready(taken)
    }

    fn poll_written(&mut self, _cx: &mut Context<'_>) -> Poll<Result<(), Late>> {
        Poll::Ready(Ok(()))
    }

    fn read_on(&mut self) {
        let mut antenna = self.0.borrow_mut();
        assert!(antenna.mode == Mode::Writing, "it was not writing");
        antenna.mode = Mode::Reading;
    }

    fn start_load(&mut self) {
        let mut antenna = self.0.borrow_mut();
        assert!(antenna.mode == Mode::Idle, "the antenna does two things at once");
        antenna.mode = Mode::Loading;
    }

    fn poll_load(&mut self, _cx: &mut Context<'_>, pulses: &[Pulse]) -> Poll<Result<usize, Late>> {
        let mut antenna = self.0.borrow_mut();
        assert!(antenna.mode == Mode::Loading, "it is not a card");
        let taken = antenna.take_load(pulses);
        Poll::Ready(taken)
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
        let mut antenna = self.0.borrow_mut();
        antenna.mode = Mode::Idle;
        antenna.field = None;
        antenna.heard.clear();
    }
}

impl Antenna {
    fn take_write(&mut self, pulses: &[Pulse]) -> Result<usize, Late> {
        let mut written = std::mem::take(&mut self.written);
        let taken = self.take(&mut written, pulses);
        self.written = written;
        taken
    }

    fn take_load(&mut self, pulses: &[Pulse]) -> Result<usize, Late> {
        let mut loaded = std::mem::take(&mut self.loaded);
        let taken = self.take(&mut loaded, pulses);
        self.loaded = loaded;
        taken
    }
}
