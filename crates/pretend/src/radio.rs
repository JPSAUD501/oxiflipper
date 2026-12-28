// SPDX-License-Identifier: GPL-3.0-only

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::task::{Context, Poll};

use oxiflipper_cc1101::{Airtime, Direct, Frequency, Law, OnAir, Region, Station, Switches};
use oxiflipper_ports::{
    self as ports, Antenna, Barred, Clock as _, Copies, Emitter as _, Late, Limits, Tuning, Untuned, Used,
};
use oxiflipper_signal::{Carrier, Pulse};

use crate::{Clock, Ear, Emitter, air::Lane, packets::Air};

/// A radio under 1 GHz. It hears what its ear is given, wherever it is tuned to, and notes what it sends. Where it can be
/// tuned, with which registers, and what it may send is up to the same code as on the device.
#[derive(Clone)]
pub struct Radio {
    pub ear: Ear,
    pub emitter: Emitter,
    front: Front,
    pub(crate) air: Rc<RefCell<Air>>,
    pub(crate) clock: Clock,
}

/// How loud it is at a frequency, in tenths of a dBm.
type Remote = Box<dyn Fn(u32) -> i16>;

/// What a job sends with, and what tells it how loud it is.
#[derive(Clone)]
struct Front {
    emitter: Emitter,
    now: Rc<Now>,
}

struct Now {
    clock: Clock,
    place: Cell<Option<Place>>,
    is_listening: Cell<bool>,
    law: Cell<&'static Law>,
    /// What the job last asked about, which is how far it may go.
    limits: Cell<Limits>,
    untuned: Cell<Option<Untuned>>,
    strength: Cell<i16>,
    /// Somebody who sends all the time, and how loud that is at each frequency.
    remote: RefCell<Option<Remote>>,
    has_module: Cell<bool>,
    is_outside: Cell<bool>,
    copies: Cell<Copies>,
    signal: RefCell<Option<Signal>>,
}

/// Where it was tuned to last, whatever it hears there.
#[derive(Clone, Copy)]
struct Place {
    frequency: Frequency,
    is_isolated: bool,
}

struct Signal {
    on_air: OnAir<'static>,
    /// When the chip is asked next whether it still sends, and still may.
    check: u64,
}

thread_local! {
    /// In milliseconds, on the clock of the device that is asked. What counts the time on the air can only call a function.
    static NOW: Cell<u64> = const { Cell::new(0) };
}

/// In milliseconds, as in the driver.
const CHECK: u64 = 250;

impl Radio {
    /// In tenths of a dBm, when nobody sends.
    pub const NOISE: i16 = -1000;

    /// It is one that the factory did not mark, so it may send in all usual bands.
    pub(crate) fn new(clock: Clock) -> Self {
        let now = Now {
            clock: clock.clone(),
            place: Cell::new(None),
            is_listening: Cell::default(),
            law: Cell::new(law(Some(Region::UNMARKED))),
            limits: Cell::default(),
            untuned: Cell::new(None),
            strength: Cell::new(Self::NOISE),
            remote: RefCell::default(),
            has_module: Cell::default(),
            is_outside: Cell::default(),
            copies: Cell::default(),
            signal: RefCell::default(),
        };
        let lane = Lane::default();
        let (ear, emitter) = (Ear::of_radio(lane.clone()), Emitter::new(clock.clone(), lane, |_| true));
        let front = Front { emitter: emitter.clone(), now: Rc::new(now) };
        Self { ear, emitter, front, air: Rc::default(), clock }
    }

    /// Where it was tuned to last, in hertz.
    pub fn frequency(&self) -> Option<u32> {
        self.front.now.place.get().map(|place| place.frequency.hertz())
    }

    /// Whether it was tuned to listen without its antenna.
    pub fn is_isolated(&self) -> bool {
        self.front.now.place.get().is_some_and(|place| place.is_isolated)
    }

    /// Whether that was the radio outside.
    pub fn is_outside(&self) -> bool {
        self.front.now.is_outside.get()
    }

    /// Where the signal goes too, since it was tuned last.
    pub fn copies(&self) -> Copies {
        self.front.now.copies.get()
    }

    /// How loud it is from now on, in tenths of a dBm.
    pub fn set_strength(&self, strength: i16) {
        self.front.now.strength.set(strength);
    }

    /// A remote that is held beside it. It says how loud that is where the radio is tuned to.
    pub fn hold(&self, remote: Option<Remote>) {
        *self.front.now.remote.borrow_mut() = remote;
    }

    /// Whether there is a radio outside from now on.
    pub fn set_module(&self, has_module: bool) {
        self.front.now.has_module.set(has_module);
    }

    /// Where it is from now on. It was not on the air there yet.
    pub fn set_region(&self, region: Option<Region>) {
        self.front.now.law.set(law(region));
    }

    /// What is wrong with it from now on.
    pub fn fail(&self, untuned: Option<Untuned>) {
        self.front.now.untuned.set(untuned);
    }
}

impl Radio {
    /// Goes where a job wants it, unless what the job said about it makes no sense to the chip.
    pub(crate) fn go_to<M>(&self, station: Result<Station<M>, Untuned>, from: Antenna) -> Result<Used, Untuned> {
        assert!(!self.ear.is_listening() && !self.emitter.is_sending(), "it is in use");
        let now = &self.front.now;
        now.is_listening.set(false);
        let Station { frequency, isolated: is_isolated, .. } = station?;
        now.untuned.get().map_or(Ok(()), Err)?;
        let is_outside = match from {
            Antenna::Automatic => now.has_module.get(),
            Antenna::Inside => false,
            Antenna::Outside if now.has_module.get() => true,
            Antenna::Outside => return Err(Untuned::NoModule),
        };
        now.is_outside.set(is_outside);
        now.place.set(Some(Place { frequency, is_isolated }));
        Ok(if is_outside { Used::Outside } else { Used::Inside })
    }
}

/// The person turned on both switches, so how far a job goes is up to what it asks for.
fn law(region: Option<Region>) -> &'static Law {
    let law = Law::new(region, Airtime::new(|| NOW.get()));
    law.switch(Switches { beyond: true, wider: true });
    // What is on the air borrows it, and a device lasts as long as its test.
    Box::leak(Box::new(law))
}

impl Now {
    fn law(&self) -> &'static Law {
        NOW.set(self.clock.time());
        self.law.get()
    }

    fn begin(&self, carrier: Carrier) -> Option<Signal> {
        let to = self.place.get().filter(|to| to.frequency.hertz() == carrier.frequency)?;
        let law = self.law();
        let on_air = law.with(self.limits.get(), |rules| law.airtime().begin(rules, to.frequency)).ok()?;
        self.answers().then(|| Signal { on_air, check: self.clock.time() + CHECK })
    }

    /// Whether the radio that it is tuned to is still there.
    fn answers(&self) -> bool {
        !self.is_outside.get() || self.has_module.get()
    }
}

impl ports::Radio for Radio {
    fn tune(&mut self, to: &Tuning<'_>) -> Result<Used, Untuned> {
        let used = self.go_to(Station::<Direct>::of(to), to.from)?;
        self.front.now.copies.set(to.copies);
        Ok(used)
    }

    fn may_send(&self, hertz: u32, limits: Limits) -> Result<(), Barred> {
        self.front.now.limits.set(limits);
        self.front.now.law().may_send(hertz, limits)
    }

    fn region(&self) -> Option<ports::Region> {
        self.front.now.law().region().map(Into::into)
    }

    fn listen(&mut self) -> (&mut dyn ports::Ear, &mut dyn ports::Meter) {
        self.front.now.is_listening.set(true);
        (&mut self.ear, &mut self.front)
    }

    fn has_module(&mut self) -> bool {
        self.front.now.has_module.get()
    }

    fn emitter(&mut self) -> &mut dyn ports::Emitter {
        &mut self.front
    }
}

impl ports::Meter for Front {
    fn strength(&mut self) -> Option<i16> {
        let remote = self.now.remote.borrow();
        let held = remote.as_ref().zip(self.now.place.get()).map(|(remote, to)| remote(to.frequency.hertz()));
        let is_there = self.now.is_listening.get() && self.now.answers();
        is_there.then(|| held.unwrap_or(self.now.strength.get()))
    }
}

impl Front {
    /// Whether the signal still goes out. The time of a band can end in the middle of it, and a module can be pulled out.
    fn check(&mut self, cx: &mut Context<'_>) -> Result<(), Late> {
        let mut signal = self.now.signal.borrow_mut();
        let going = signal.as_mut().ok_or(Late)?;
        let time = self.now.clock.time();
        if time >= going.check {
            NOW.set(time);
            if going.on_air.confirm().is_err() || !self.now.answers() {
                *signal = None;
                self.emitter.rest();
                return Err(Late);
            }
            going.check = time + CHECK;
        }
        let _ = self.now.clock.poll_until(cx, going.check);
        Ok(())
    }
}

impl ports::Emitter for Front {
    fn start(&mut self, carrier: Carrier) {
        self.rest();
        self.now.is_listening.set(false);
        let signal = self.now.begin(carrier);
        if signal.is_some() {
            self.emitter.start(carrier);
        }
        self.now.signal.replace(signal);
    }

    fn poll_play(&mut self, cx: &mut Context<'_>, pulses: &[Pulse]) -> Poll<Result<usize, Late>> {
        self.check(cx)?;
        self.emitter.poll_play(cx, pulses)
    }

    fn poll_left(&mut self, cx: &mut Context<'_>, microseconds: u32) -> Poll<Result<(), Late>> {
        self.check(cx)?;
        self.emitter.poll_left(cx, microseconds)
    }

    fn rest(&mut self) {
        NOW.set(self.now.clock.time());
        if self.now.signal.take().is_some() {
            self.emitter.rest();
        }
    }
}
