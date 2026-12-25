// SPDX-License-Identifier: GPL-3.0-only

use std::cell::RefCell;
use std::rc::Rc;
use std::task::{Context, Poll};

use oxiflipper_design::Text;
use oxiflipper_hid::{Lamps, Name, Report};
use oxiflipper_ports::{self as ports, Clock as _, Gone, Me, NotReady, WakerSlot};

use crate::Clock;

/// A computer that a test connects and takes away, and that keeps what was typed. It takes a millisecond for each report.
#[derive(Clone)]
pub struct Computer(Rc<RefCell<Desk>>, Clock);

#[derive(Default)]
struct Desk {
    is_there: bool,
    /// Since when it knows the keyboard.
    since: Option<u64>,
    me: Option<Me>,
    is_typing: bool,
    in_use: Option<Text<32>>,
    is_broken: bool,
    lamps: Option<Lamps>,
    typed: Vec<Report>,
    /// When the report that goes out is there.
    sent_at: Option<u64>,
    taker: WakerSlot,
}

impl Computer {
    pub(crate) fn new(clock: Clock) -> Self {
        Self(Rc::default(), clock)
    }

    fn change(&self, change: impl FnOnce(&mut Desk)) {
        let mut desk = self.0.borrow_mut();
        change(&mut desk);
        let listens = desk.is_there && desk.me.is_some();
        desk.since = if listens { desk.since.or(Some(self.1.now())) } else { None };
        desk.taker.wake();
    }

    pub fn connect(&self) {
        self.change(|desk| desk.is_there = true);
    }

    pub fn take_away(&self) {
        self.change(|desk| desk.is_there = false);
    }

    /// Something else has the cable and the radio.
    pub fn set_in_use(&self, by: &str) {
        self.0.borrow_mut().in_use = Some(Text::of(by));
    }

    /// The radio does not start.
    pub fn set_broken(&self, is_broken: bool) {
        self.0.borrow_mut().is_broken = is_broken;
    }

    pub fn set_lamps(&self, lamps: Lamps) {
        self.0.borrow_mut().lamps = Some(lamps);
    }

    pub fn is_in_use(&self) -> bool {
        self.0.borrow().in_use.is_some()
    }

    /// Somebody still types, or may.
    pub fn is_typing(&self) -> bool {
        self.0.borrow().is_typing
    }

    pub fn me(&self) -> Option<Me> {
        self.0.borrow().me
    }

    /// What came since the last time.
    pub fn take(&self) -> Vec<Report> {
        std::mem::take(&mut self.0.borrow_mut().typed)
    }
}

impl ports::Keyboard for Computer {
    fn begin(&mut self, me: &Me, takes_over: bool) -> Result<(), NotReady> {
        {
            let mut desk = self.0.borrow_mut();
            if desk.is_broken {
                return Err(NotReady::Failed);
            }
            if let Some(by) = desk.in_use.clone().filter(|_| !takes_over) {
                return Err(NotReady::InUse(by));
            }
            (desk.in_use, desk.is_typing) = (None, true);
            if desk.me != Some(*me) {
                (desk.me, desk.since) = (Some(*me), None);
            }
        }
        self.change(|_| {});
        Ok(())
    }

    fn poll_computer(&mut self, cx: &mut Context<'_>, known: Option<u64>) -> Poll<Option<u64>> {
        let desk = self.0.borrow();
        if desk.since != known {
            return Poll::Ready(desk.since);
        }
        desk.taker.register(cx.waker());
        Poll::Pending
    }

    fn poll_send(&mut self, cx: &mut Context<'_>, report: &Report) -> Poll<Result<(), Gone>> {
        let mut desk = self.0.borrow_mut();
        if desk.since.is_none() {
            desk.sent_at = None;
            return Poll::Ready(Err(Gone));
        }
        let now = self.1.now();
        let at = *desk.sent_at.get_or_insert(now + 1);
        if self.1.poll_until(cx, at).is_pending() {
            return Poll::Pending;
        }
        desk.sent_at = None;
        desk.typed.push(*report);
        Poll::Ready(Ok(()))
    }

    fn called(&self) -> Name<19> {
        match self.0.borrow().me {
            Some(Me::Bluetooth { name, .. }) if !name.is_empty() => name,
            _ => Name::new("Keyboard Abcde"),
        }
    }

    fn lamps(&self) -> Option<Lamps> {
        self.0.borrow().lamps
    }

    fn rest(&mut self) {
        let mut desk = self.0.borrow_mut();
        (desk.is_typing, desk.sent_at) = (false, None);
    }
}
