// SPDX-License-Identifier: GPL-3.0-only

use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;
use std::task::{Context, Poll};

use oxiflipper_ports::{self as ports, Clock as _, Heard, Late, WakerSlot};
use oxiflipper_signal::{Carrier, Level, Pulse};
use oxiflipper_subghz::Debounce;

use crate::Clock;

/// Hears the pulses that a test gives, as fast as they are taken.
#[derive(Clone, Default)]
pub struct Ear(Rc<RefCell<Hearing>>);

#[derive(Default)]
struct Hearing {
    /// How long a silence has to be, while somebody listens.
    silence: Option<u32>,
    waiting: VecDeque<Waiting>,
    taker: WakerSlot,
    /// The one of the radio leaves out the cuts of noise, as the driver does, so a pulse is only heard with the next one.
    debounce: Option<Debounce>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Waiting {
    Pulse(Pulse),
    Silence,
    Lost,
}

impl Ear {
    /// How many pulses wait for whoever is slow. After that they are lost, as in a driver.
    pub const ROOM: usize = 256;

    pub(crate) fn new() -> Self {
        Self::default()
    }

    pub(crate) fn of_radio() -> Self {
        Self(Rc::new(RefCell::new(Hearing { debounce: Some(Debounce::default()), ..Hearing::default() })))
    }

    pub fn is_listening(&self) -> bool {
        self.0.borrow().silence.is_some()
    }

    /// Something sends these. Nobody hears them unless somebody listens.
    pub fn give(&self, pulses: impl IntoIterator<Item = Pulse>) {
        pulses.into_iter().for_each(|pulse| {
            let mut hearing = self.0.borrow_mut();
            let Some(silence) = hearing.silence else { return };
            if pulse.level() == Level::Low && pulse.length() >= silence {
                hearing.be_silent();
            }
            let whole = hearing.debounce.as_mut().map_or(Some(pulse), |debounce| debounce.feed(pulse));
            if let Some(pulse) = whole {
                hearing.put(Waiting::Pulse(pulse));
            }
        });
    }

    /// Nothing is sent for a long time.
    pub fn give_silence(&self) {
        if self.is_listening() {
            self.0.borrow_mut().be_silent();
        }
    }

    /// Some pulses came too fast.
    pub fn lose(&self) {
        if self.is_listening() {
            let mut hearing = self.0.borrow_mut();
            hearing.forget();
            hearing.put(Waiting::Lost);
        }
    }
}

impl Hearing {
    fn be_silent(&mut self) {
        if let Some(last) = self.debounce.as_mut().and_then(Debounce::silence) {
            self.put(Waiting::Pulse(last));
        }
        self.put(Waiting::Silence);
    }

    fn forget(&mut self) {
        self.debounce = self.debounce.map(|_| Debounce::default());
    }

    fn put(&mut self, new: Waiting) {
        match self.waiting.back() {
            // A silence is told once, and what follows a loss is lost with it until somebody looks.
            Some(Waiting::Lost) if self.waiting.len() > Ear::ROOM => return,
            Some(last) if *last == new && new == Waiting::Silence => return,
            _ if self.waiting.len() >= Ear::ROOM => self.waiting.push_back(Waiting::Lost),
            _ => self.waiting.push_back(new),
        }
        self.taker.wake();
    }
}

impl ports::Ear for Ear {
    fn listen(&mut self, silence: u32) {
        let mut hearing = self.0.borrow_mut();
        assert!(hearing.silence.is_none(), "two listen at once");
        hearing.silence = Some(silence);
    }

    fn poll_hear(&mut self, cx: &mut Context<'_>, into: &mut [Pulse]) -> Poll<Heard> {
        let mut hearing = self.0.borrow_mut();
        assert!(hearing.silence.is_some(), "nobody told it to listen");
        match hearing.waiting.front() {
            None => {
                hearing.taker.register(cx.waker());
                return Poll::Pending;
            }
            Some(Waiting::Pulse(_)) => {}
            Some(other) => {
                let heard = if *other == Waiting::Lost { Heard::Lost } else { Heard::Silence };
                hearing.waiting.pop_front();
                return Poll::Ready(heard);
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
        hearing.silence = None;
        hearing.waiting.clear();
        hearing.forget();
    }
}

/// Sends pulses at the pace of the clock, and notes what went out.
#[derive(Clone)]
pub struct Emitter(Rc<RefCell<Sending>>);

struct Sending {
    clock: Clock,
    plays: Vec<Play>,
    /// In microseconds, when the last pulse that it has ends. None while it is at rest.
    ends_at: Option<u64>,
    /// Whoever has the pulses had to wait for it, so they go out.
    is_out: bool,
    /// How many pulses it still takes before it is late.
    is_late_after: Option<usize>,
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

    pub(crate) fn new(clock: Clock) -> Self {
        Self(Rc::new(RefCell::new(Sending {
            clock,
            plays: Vec::new(),
            ends_at: None,
            is_out: false,
            is_late_after: None,
        })))
    }

    pub fn is_sending(&self) -> bool {
        self.0.borrow().ends_at.is_some()
    }

    /// What went out until now. A pulse that was cut is in it with the part that was sent.
    pub fn plays(&self) -> Vec<Play> {
        let sending = self.0.borrow();
        let now = sending.now();
        let mut plays = sending.plays.clone();
        if sending.ends_at.is_some()
            && let Some(play) = plays.last_mut()
        {
            play.cut(now);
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

    /// Waits until so many microseconds or fewer are left.
    fn poll_left(&self, cx: &mut Context<'_>, left: u64) -> Poll<()> {
        let moment = self.ends_at.unwrap_or(0).saturating_sub(left);
        self.clock.poll_until(cx, moment.div_ceil(1000))
    }

    /// Nothing went out while the pulses were brought.
    fn hold(&mut self) {
        let now = self.now();
        if let (false, Some(ends_at), Some(play)) = (self.is_out, &mut self.ends_at, self.plays.last_mut()) {
            *ends_at += now - play.started_at;
            play.started_at = now;
        }
    }

    /// There is nothing more to send, and there should be.
    fn is_late(&self) -> bool {
        self.is_out && self.ends_at.is_some_and(|ends_at| ends_at < self.now())
    }
}

impl ports::Emitter for Emitter {
    fn start(&mut self, carrier: Carrier) {
        let mut sending = self.0.borrow_mut();
        assert!(sending.ends_at.is_none(), "two send at once");
        let now = sending.now();
        (sending.ends_at, sending.is_out) = (Some(now), false);
        sending.plays.push(Play { carrier, pulses: Vec::new(), started_at: now });
    }

    fn poll_play(&mut self, cx: &mut Context<'_>, pulses: &[Pulse]) -> Poll<Result<usize, Late>> {
        let mut sending = self.0.borrow_mut();
        let sending = &mut *sending;
        if sending.is_late_after == Some(0) || sending.is_late() {
            sending.is_late_after = None;
            return Poll::Ready(Err(Late));
        }
        sending.hold();
        let now = sending.now();
        let ends_at = sending.ends_at.expect("nobody started it");
        let play = sending.plays.last_mut().expect("the one that started");
        let mut ahead = 0;
        let mut end = ends_at;
        for pulse in play.pulses.iter().rev() {
            if end <= now {
                break;
            }
            ahead += 1;
            end = end.saturating_sub(pulse.length().into());
        }
        if ahead == Self::ROOM {
            // It asks for more once half of it is out.
            let half = play.pulses.iter().rev().take(Self::ROOM / 2).map(|pulse| u64::from(pulse.length())).sum();
            let _ = sending.poll_left(cx, half);
            sending.is_out = true;
            return Poll::Pending;
        }
        let count = pulses.len().min(Self::ROOM - ahead).min(sending.is_late_after.unwrap_or(usize::MAX));
        for pulse in &pulses[..count] {
            play.pulses.push(*pulse);
            sending.ends_at = sending.ends_at.map(|end| end + u64::from(pulse.length()));
        }
        sending.is_late_after = sending.is_late_after.map(|left| left - count);
        Poll::Ready(Ok(count))
    }

    fn poll_left(&mut self, cx: &mut Context<'_>, microseconds: u32) -> Poll<Result<(), Late>> {
        let mut sending = self.0.borrow_mut();
        if microseconds > 0 && sending.is_late() {
            return Poll::Ready(Err(Late));
        }
        sending.hold();
        let left = sending.poll_left(cx, microseconds.into());
        sending.is_out |= left.is_pending();
        left.map(Ok)
    }

    fn rest(&mut self) {
        let mut sending = self.0.borrow_mut();
        let now = sending.now();
        if sending.ends_at.take().is_some()
            && let Some(play) = sending.plays.last_mut()
        {
            play.cut(now);
        }
    }
}
