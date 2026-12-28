// SPDX-License-Identifier: GPL-3.0-only

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::task::{Context, Poll};

use oxiflipper_hid::{Keyboard, Lamps, Mouse, Name, Report};
use oxiflipper_ports::computer::{
    self as ports, Asker, Down, Gone, LEAVES_AFTER, LETS_GO_AFTER, Link, Role, State, Way,
};
use oxiflipper_ports::{Clock as _, WakerSlot};

use crate::Clock;

/// A computer that the device can be a keyboard to. It notes all that it is told.
#[derive(Clone)]
pub struct Computer(Rc<Inside>);

/// A report, and when it came, in milliseconds since the device started.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Told {
    pub at: u64,
    pub report: Report,
}

/// What else in the device has the cable and the radio.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Other {
    /// It ends when the person opens a remote.
    GivesWay,
    /// It cannot be ended without damage.
    Stays,
}

struct Inside {
    clock: Clock,
    role: Cell<Option<Role>>,
    there: Cell<Option<Way>>,
    other: Cell<Option<Other>>,
    is_asleep: Cell<bool>,
    lamps: Cell<Lamps>,
    down: Cell<Down>,
    /// Since when no job has it.
    rested: Cell<Option<u64>>,
    told: RefCell<Vec<Told>>,
    waiting: WakerSlot,
}

impl Computer {
    pub(crate) fn new(clock: Clock) -> Self {
        Self(Rc::new(Inside {
            clock,
            role: Cell::default(),
            there: Cell::default(),
            other: Cell::default(),
            is_asleep: Cell::default(),
            lamps: Cell::default(),
            down: Cell::default(),
            rested: Cell::default(),
            told: RefCell::default(),
            waiting: WakerSlot::new(),
        }))
    }

    /// Somebody plugs it in, or chooses the device by Bluetooth. None takes it away.
    pub fn set_there(&self, way: Option<Way>) {
        self.0.there.set(way);
        if way.is_none() {
            self.0.down.take();
        }
        self.0.waiting.wake();
    }

    pub fn set_lamps(&self, lamps: Lamps) {
        self.0.lamps.set(lamps);
        self.0.waiting.wake();
    }

    pub fn set_other(&self, other: Option<Other>) {
        self.0.other.set(other);
        self.0.waiting.wake();
    }

    /// It goes to sleep. A keyboard on its cable can wake it.
    pub fn sleep(&self) {
        self.0.is_asleep.set(true);
        self.0.down.take();
        self.0.waiting.wake();
    }

    /// What the device is to it now, if it is there.
    pub fn role(&self) -> Option<Role> {
        self.settle();
        self.0.role.get()
    }

    /// What is down.
    pub fn down(&self) -> Down {
        self.settle();
        self.0.down.get()
    }

    /// What came since the last time.
    pub fn take(&self) -> Vec<Told> {
        self.settle();
        self.0.told.take()
    }

    /// What the time did to a link that no job has.
    fn settle(&self) {
        let Some(rested) = self.0.rested.get() else { return };
        let now = self.0.clock.now();
        let (let_go, left) = (rested + u64::from(LETS_GO_AFTER), rested + u64::from(LEAVES_AFTER));
        if now >= let_go {
            let down = self.0.down.get();
            let nothing = Down::default();
            let ups = [
                (down.keyboard != nothing.keyboard).then(|| Report::Keyboard(Keyboard::default())),
                (down.media != nothing.media).then_some(Report::Media(nothing.media)),
                (down.buttons != nothing.buttons).then(|| Report::Mouse(Mouse::default())),
            ];
            ups.into_iter().flatten().for_each(|report| self.note(let_go, report));
        }
        if now >= left {
            self.0.role.take();
        }
    }

    fn note(&self, at: u64, report: Report) {
        let mut down = self.0.down.get();
        match report {
            Report::Keyboard(keyboard) => down.keyboard = keyboard,
            Report::Mouse(mouse) => down.buttons = mouse.buttons,
            Report::Media(media) => down.media = media,
        }
        self.0.down.set(down);
        self.0.told.borrow_mut().push(Told { at, report });
    }

    fn state(&self) -> State {
        let chosen = self.0.role.get().and_then(|role| role.way);
        let there = self.0.there.get().filter(|there| chosen.is_none_or(|way| way == *there));
        let link = match there {
            _ if self.0.other.get().is_some() => Link::InUse,
            Some(Way::Cable) if self.0.is_asleep.get() => Link::Asleep,
            Some(way) => Link::Here(way),
            None => Link::Waits(chosen.unwrap_or(Way::Bluetooth)),
        };
        let lamps = if matches!(link, Link::Here(_)) { self.0.lamps.get() } else { Lamps::default() };
        State { link, lamps }
    }
}

impl ports::Computer for Computer {
    fn join(&self, role: &Role, by: Asker) {
        self.settle();
        self.0.rested.take();
        let before = self.0.role.get().filter(|before| role.way.is_none() && Role { way: None, ..*before } == *role);
        self.0.role.set(before.or(Some(*role)));
        let stays = |other: &Other| by == Asker::Program || *other == Other::Stays;
        self.0.other.set(self.0.other.get().filter(stays));
    }

    fn now(&self) -> Option<State> {
        self.settle();
        (self.0.role.get().is_some() || self.0.other.get().is_some()).then(|| self.state())
    }

    fn poll_state(&self, cx: &mut Context<'_>, known: Option<State>) -> Poll<State> {
        let state = self.state();
        if known != Some(state) {
            return Poll::Ready(state);
        }
        self.0.waiting.register(cx.waker());
        Poll::Pending
    }

    fn poll_send(&self, _: &mut Context<'_>, report: Report) -> Poll<Result<(), Gone>> {
        if !matches!(self.state().link, Link::Here(_)) {
            return Poll::Ready(Err(Gone));
        }
        self.note(self.0.clock.now(), report);
        Poll::Ready(Ok(()))
    }

    fn wake(&self) {
        self.0.is_asleep.set(false);
        self.0.waiting.wake();
    }

    fn down(&self) -> Down {
        self.0.down.get()
    }

    fn rest(&self) {
        self.0.rested.set(Some(self.0.clock.now()));
    }

    fn called(&self, name: &str) -> Name<19> {
        Name::new(if name.is_empty() { "Control Abcde" } else { name })
    }
}
