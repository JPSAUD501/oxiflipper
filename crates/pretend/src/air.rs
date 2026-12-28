// SPDX-License-Identifier: GPL-3.0-only

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::Rc;
use std::task::{Context, Poll};

use oxiflipper_ports::{self as ports, Clock as _, Heard, Late, WakerSlot, codes::Debounce};
use oxiflipper_signal::{Carrier, Level, Pulse};

use crate::Clock;

/// What an ear and an emitter of the same part have between them. Only one of them can use it at a time, as on the device,
/// and the first one goes first.
#[derive(Clone, Default)]
pub(crate) struct Lane(Rc<Way>);

#[derive(Default)]
struct Way {
    is_taken: Cell<bool>,
    waiting: WakerSlot,
}

impl Lane {
    fn take(&self) -> Option<Taken> {
        (!self.0.is_taken.replace(true)).then(|| Taken(self.clone()))
    }
}

struct Taken(Lane);

impl Drop for Taken {
    fn drop(&mut self) {
        let way = &self.0.0;
        way.is_taken.set(false);
        way.waiting.wake();
    }
}

/// Hears the pulses that a test gives, as fast as they are taken.
#[derive(Clone)]
pub struct Ear(Rc<RefCell<Hearing>>);

struct Hearing {
    lane: Lane,
    /// How long a silence has to be, while somebody listens.
    silence: Option<u32>,
    /// None while the emitter has the lane. Nothing is heard then.
    listens: Option<Taken>,
    waiting: VecDeque<Waiting>,
    taker: WakerSlot,
    /// The one of the radio leaves out the cuts of noise, as the driver does, so a pulse is only heard with the next one.
    debounce: Option<Debounce>,
    /// Since the last light. What was dark before the first one is of no signal, and nobody hears of it.
    dark: Dark,
    /// Nothing more fits before somebody looks.
    is_full: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Dark {
    Always,
    /// The same, after a loss: a silence is told then too.
    SinceLoss,
    /// So many microseconds. It is told when the light comes back, because only then is it over.
    For(u32),
    /// The same, and the silence was told.
    Silent(u32),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Waiting {
    Pulse(Pulse),
    Silence,
    Lost,
}

impl Ear {
    /// How many pulses wait for whoever is slow. After that they are lost, as in a driver.
    pub const ROOM: usize = 1024;

    pub(crate) fn new(lane: Lane) -> Self {
        Self::with(lane, None)
    }

    pub(crate) fn of_radio(lane: Lane) -> Self {
        Self::with(lane, Some(Debounce::default()))
    }

    fn with(lane: Lane, debounce: Option<Debounce>) -> Self {
        Self(Rc::new(RefCell::new(Hearing {
            lane,
            silence: None,
            listens: None,
            waiting: VecDeque::new(),
            taker: WakerSlot::new(),
            debounce,
            dark: Dark::Always,
            is_full: false,
        })))
    }

    pub fn is_listening(&self) -> bool {
        self.0.borrow().silence.is_some()
    }

    /// Something sends these. Nobody hears them unless somebody listens.
    pub fn give(&self, pulses: impl IntoIterator<Item = Pulse>) {
        for pulse in pulses {
            let mut hearing = self.0.borrow_mut();
            if hearing.begin() {
                hearing.hear(pulse);
            }
        }
    }

    /// Nothing is sent for a long time.
    pub fn give_silence(&self) {
        let mut hearing = self.0.borrow_mut();
        if hearing.begin()
            && let Some(silence) = hearing.silence
        {
            hearing.hear(Pulse::low(silence));
        }
    }

    /// Some pulses came too fast, and are gone with all that nobody took.
    pub fn lose(&self) {
        let mut hearing = self.0.borrow_mut();
        if hearing.listens.is_some() {
            hearing.lose();
        }
    }
}

impl Hearing {
    /// What the debounce held.
    fn forget(&mut self) {
        self.debounce = self.debounce.map(|_| Debounce::default());
    }

    fn begin(&mut self) -> bool {
        if self.silence.is_some() && self.listens.is_none() {
            self.listens = self.lane.take();
        }
        self.listens.is_some()
    }

    fn hear(&mut self, pulse: Pulse) {
        if pulse.level() == Level::High {
            if let Dark::For(length) | Dark::Silent(length) = self.dark {
                self.put(Waiting::Pulse(Pulse::low(length)));
            }
            self.dark = Dark::For(0);
            return self.put(Waiting::Pulse(pulse));
        }
        let is_silence = |length: u32| self.silence.is_some_and(|silence| length >= silence);
        let (dark, is_told) = match self.dark {
            Dark::Always => (Dark::Always, false),
            Dark::SinceLoss if is_silence(pulse.length()) => (Dark::Always, true),
            Dark::SinceLoss => (Dark::SinceLoss, false),
            Dark::Silent(before) => (Dark::Silent(before.saturating_add(pulse.length())), false),
            Dark::For(before) => match before.saturating_add(pulse.length()) {
                length if is_silence(length) => (Dark::Silent(length), true),
                length => (Dark::For(length), false),
            },
        };
        self.dark = dark;
        if is_told {
            self.put(Waiting::Silence);
        }
    }

    /// A pulse that is over, or a silence.
    fn put(&mut self, new: Waiting) {
        let Some(debounce) = &mut self.debounce else { return self.keep(new) };
        let whole = match new {
            Waiting::Pulse(pulse) => debounce.feed(pulse),
            Waiting::Silence | Waiting::Lost => debounce.silence(),
        };
        whole.into_iter().for_each(|pulse| self.keep(Waiting::Pulse(pulse)));
        if !matches!(new, Waiting::Pulse(_)) {
            self.keep(new);
        }
    }

    fn keep(&mut self, new: Waiting) {
        if self.is_full {
            return;
        }
        if self.waiting.len() == Ear::ROOM {
            self.lose();
            self.is_full = true;
            return;
        }
        self.waiting.push_back(new);
        self.taker.wake();
    }

    fn lose(&mut self) {
        self.waiting.clear();
        self.waiting.push_back(Waiting::Lost);
        self.dark = Dark::SinceLoss;
        self.forget();
        self.taker.wake();
    }
}

impl ports::Ear for Ear {
    fn listen(&mut self, silence: u32) {
        self.rest();
        let mut hearing = self.0.borrow_mut();
        hearing.silence = Some(silence);
        hearing.begin();
    }

    fn poll_hear(&mut self, cx: &mut Context<'_>, into: &mut [Pulse]) -> Poll<Heard> {
        let mut hearing = self.0.borrow_mut();
        assert!(hearing.silence.is_some(), "nobody told it to listen");
        if !hearing.begin() {
            hearing.lane.0.waiting.register(cx.waker());
            return Poll::Pending;
        }
        match hearing.waiting.front() {
            None => {
                hearing.taker.register(cx.waker());
                return Poll::Pending;
            }
            Some(Waiting::Pulse(_)) => {}
            Some(Waiting::Silence) => {
                hearing.waiting.pop_front();
                return Poll::Ready(Heard::Silence);
            }
            Some(Waiting::Lost) => {
                hearing.waiting.pop_front();
                if hearing.is_full {
                    (hearing.is_full, hearing.dark) = (false, Dark::SinceLoss);
                }
                return Poll::Ready(Heard::Lost);
            }
        }
        let mut count = 0;
        while let (Some(Waiting::Pulse(pulse)), Some(place)) = (hearing.waiting.front(), into.get_mut(count)) {
            *place = *pulse;
            count += 1;
            hearing.waiting.pop_front();
        }
        Poll::Ready(Heard::Pulses(count))
    }

    fn rest(&mut self) {
        let mut hearing = self.0.borrow_mut();
        (hearing.silence, hearing.listens) = (None, None);
        (hearing.dark, hearing.is_full) = (Dark::Always, false);
        hearing.waiting.clear();
        hearing.forget();
    }
}

/// Sends pulses at the pace of the clock, and notes what went out.
#[derive(Clone)]
pub struct Emitter(Rc<RefCell<Sending>>);

struct Sending {
    clock: Clock,
    lane: Lane,
    has: fn(Carrier) -> bool,
    plays: Vec<Play>,
    state: State,
    /// How many pulses it still takes before it is late.
    is_late_after: Option<usize>,
}

enum State {
    Rests,
    /// It was told to start, and nobody gave it a pulse.
    Waits(Carrier),
    /// It has pulses, and nothing is out yet.
    Fills(Carrier, Vec<Pulse>, Taken),
    /// The last of the plays goes out.
    Sends {
        /// In microseconds, when the last pulse that it has ends.
        ends_at: u64,
        /// There are no more after it.
        is_last: bool,
        _lane: Taken,
    },
    /// It could not, or not in time.
    Late,
}

/// What went out from a start to a rest.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Play {
    pub carrier: Carrier,
    pub pulses: Vec<Pulse>,
    /// In microseconds since the device started.
    pub started_at: u64,
}

impl Emitter {
    /// How many pulses it has ahead.
    pub const ROOM: usize = 64;

    /// `has` says which carriers there are.
    pub(crate) fn new(clock: Clock, lane: Lane, has: fn(Carrier) -> bool) -> Self {
        Self(Rc::new(RefCell::new(Sending {
            clock,
            lane,
            has,
            plays: Vec::new(),
            state: State::Rests,
            is_late_after: None,
        })))
    }

    pub fn is_sending(&self) -> bool {
        !matches!(self.0.borrow().state, State::Rests)
    }

    /// What went out until now. A pulse that was cut is in it with the part that was sent.
    pub fn plays(&self) -> Vec<Play> {
        let sending = self.0.borrow();
        let mut plays = sending.plays.clone();
        if let State::Sends { .. } = sending.state
            && let Some(play) = plays.last_mut()
        {
            play.cut(sending.now());
        }
        plays
    }

    /// It runs dry after so many more pulses, as if something had held up the processor.
    pub fn be_late_after(&self, pulses: usize) {
        self.0.borrow_mut().is_late_after = Some(pulses);
    }
}

impl Play {
    /// Takes away what had not gone out by then.
    fn cut(&mut self, now: u64) {
        let mut at = self.started_at;
        self.pulses.retain_mut(|pulse| {
            let left = now.saturating_sub(at);
            at += u64::from(pulse.length());
            if left < u64::from(pulse.length()) {
                *pulse = Pulse::new(pulse.level(), left as u32);
            }
            left > 0
        });
    }
}

impl Sending {
    fn now(&self) -> u64 {
        self.clock.time() * 1000
    }

    /// Everything off, and what did not go out is in no play.
    fn stop(&mut self, state: State) {
        let now = self.now();
        if let State::Sends { .. } = std::mem::replace(&mut self.state, state)
            && let Some(play) = self.plays.last_mut()
        {
            play.cut(now);
        }
    }

    fn late<T>(&mut self) -> Poll<Result<T, Late>> {
        self.stop(State::Late);
        Poll::Ready(Err(Late))
    }

    /// What it has goes out from now on.
    fn send(&mut self) {
        match std::mem::replace(&mut self.state, State::Late) {
            State::Fills(carrier, pulses, lane) => {
                let started_at = self.now();
                let ends_at = started_at + length(&pulses);
                self.plays.push(Play { carrier, pulses, started_at });
                self.state = State::Sends { ends_at, is_last: false, _lane: lane };
            }
            state => self.state = state,
        }
    }

    /// Waits until so many microseconds or fewer are left.
    fn poll_until_left(&self, cx: &mut Context<'_>, ends_at: u64, left: u64) -> Poll<()> {
        self.clock.poll_until(cx, ends_at.saturating_sub(left).div_ceil(1000))
    }
}

fn length<'p>(pulses: impl IntoIterator<Item = &'p Pulse>) -> u64 {
    pulses.into_iter().map(|pulse| u64::from(pulse.length())).sum()
}

impl ports::Emitter for Emitter {
    fn start(&mut self, carrier: Carrier) {
        self.0.borrow_mut().stop(State::Waits(carrier));
    }

    fn poll_play(&mut self, cx: &mut Context<'_>, pulses: &[Pulse]) -> Poll<Result<usize, Late>> {
        let mut sending = self.0.borrow_mut();
        let sending = &mut *sending;
        if sending.is_late_after == Some(0) {
            sending.is_late_after = None;
            return sending.late();
        }
        if let State::Waits(carrier) = sending.state {
            sending.state = match sending.lane.take().filter(|_| (sending.has)(carrier)) {
                Some(lane) => State::Fills(carrier, Vec::new(), lane),
                None => State::Late,
            };
        }
        let now = sending.now();
        let (waiting, ends_at) = match (&mut sending.state, sending.plays.last_mut()) {
            (State::Fills(_, pulses, _), _) => (pulses, None),
            (State::Sends { ends_at, is_last: false, .. }, Some(play)) if *ends_at >= now => {
                (&mut play.pulses, Some(ends_at))
            }
            (State::Rests, _) => panic!("nobody started it"),
            _ => return sending.late(),
        };
        let mut ahead = waiting.len();
        if let Some(ends_at) = &ends_at {
            let mut end = **ends_at;
            ahead = waiting
                .iter()
                .rev()
                .take_while(|pulse| {
                    let is_ahead = end > now;
                    end = end.saturating_sub(pulse.length().into());
                    is_ahead
                })
                .count();
        }
        if ahead >= Self::ROOM {
            // It asks for more once half of it is out.
            let half = length(waiting.iter().rev().take(Self::ROOM / 2));
            sending.send();
            if let State::Sends { ends_at, .. } = sending.state {
                let _ = sending.poll_until_left(cx, ends_at, half);
            }
            return Poll::Pending;
        }
        let count = pulses.len().min(Self::ROOM - ahead).min(sending.is_late_after.unwrap_or(usize::MAX));
        waiting.extend(&pulses[..count]);
        if let Some(ends_at) = ends_at {
            *ends_at += length(&pulses[..count]);
        }
        sending.is_late_after = sending.is_late_after.map(|left| left - count);
        Poll::Ready(Ok(count))
    }

    fn poll_left(&mut self, cx: &mut Context<'_>, microseconds: u32) -> Poll<Result<(), Late>> {
        let mut sending = self.0.borrow_mut();
        // It waits for the first time, so there is as much as it wants.
        sending.send();
        let now = sending.now();
        match &mut sending.state {
            State::Sends { ends_at, is_last, .. } if *is_last || *ends_at >= now => {
                *is_last |= microseconds == 0;
                let ends_at = *ends_at;
                sending.poll_until_left(cx, ends_at, microseconds.into()).map(Ok)
            }
            State::Rests => panic!("nobody started it"),
            _ => sending.late(),
        }
    }

    fn rest(&mut self) {
        self.0.borrow_mut().stop(State::Rests);
    }
}
