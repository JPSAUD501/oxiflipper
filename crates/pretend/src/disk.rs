// SPDX-License-Identifier: GPL-3.0-only

use std::cell::RefCell;
use std::rc::Rc;
use std::task::{Context, Poll, Waker};

use oxiflipper_design::Text;
use oxiflipper_ports::disk::{self as ports, End, Image, Passed, State, User};

/// The cable, and a computer at it that takes a disk as soon as there is one. What it does with it is up to the test. No
/// file is opened.
#[derive(Clone)]
pub struct Disk(Rc<RefCell<Inside>>);

struct Inside {
    has_cable: bool,
    /// Whoever else has the cable.
    user: Option<User>,
    /// The file, and whether it is only for reading.
    lent: Option<(String, bool)>,
    passed: Passed,
    end: Option<End>,
    is_writing: bool,
    waker: Option<Waker>,
}

impl Disk {
    pub(crate) fn new() -> Self {
        Self(Rc::new(RefCell::new(Inside {
            has_cable: true,
            user: None,
            lent: None,
            passed: Passed::default(),
            end: None,
            is_writing: false,
            waker: None,
        })))
    }

    fn change(&self, change: impl FnOnce(&mut Inside)) {
        let mut inside = self.0.borrow_mut();
        change(&mut inside);
        if let Some(waker) = inside.waker.take() {
            waker.wake();
        }
    }

    /// A disk is over with the cable that comes out, and waits for one that was never there.
    pub fn set_cable(&self, has_cable: bool) {
        self.change(|inside| {
            if inside.has_cable && !has_cable && inside.lent.is_some() {
                inside.end = Some(End::Unplugged);
            }
            inside.has_cable = has_cable;
        });
    }

    /// Something else uses the cable, or nothing does any more.
    pub fn set_user(&self, user: Option<&str>) {
        self.change(|inside| inside.user = user.map(Text::of));
    }

    /// How much the computer read and wrote until now.
    pub fn set_passed(&self, passed: Passed) {
        self.change(|inside| inside.passed = passed);
    }

    /// The computer is in the middle of a write, and until that is over the file does not come back.
    pub fn set_writing(&self, is_writing: bool) {
        self.change(|inside| inside.is_writing = is_writing);
    }

    /// As when the computer ejects it.
    pub fn end(&self, end: End) {
        self.change(|inside| inside.end = Some(end));
    }

    /// The path of the file that the computer has, and whether that is only for reading.
    pub fn lent(&self) -> Option<(String, bool)> {
        self.0.borrow().lent.clone()
    }
}

impl ports::Disk for Disk {
    fn begin(&mut self, image: &Image<'_>, takes_over: bool) -> Result<(), User> {
        self.rest();
        let mut inside = self.0.borrow_mut();
        if takes_over {
            inside.user = None;
        }
        if let Some(user) = &inside.user {
            return Err(user.clone());
        }
        inside.lent = Some((image.path.text().as_str().to_owned(), image.is_read_only));
        (inside.passed, inside.end) = (Passed::default(), None);
        Ok(())
    }

    fn poll_state(&mut self, cx: &mut Context<'_>, known: Option<State>) -> Poll<State> {
        let mut inside = self.0.borrow_mut();
        let state = match inside.end {
            Some(end) => State::Over(end),
            None if inside.lent.is_none() => State::Over(End::Stopped),
            None if inside.has_cable => State::Out(inside.passed),
            None => State::NoCable,
        };
        if Some(state) != known {
            return Poll::Ready(state);
        }
        inside.waker = Some(cx.waker().clone());
        Poll::Pending
    }

    fn rest(&mut self) {
        self.change(|inside| inside.lent = None);
    }

    fn poll_back(&mut self, cx: &mut Context<'_>) -> Poll<()> {
        let mut inside = self.0.borrow_mut();
        if !inside.is_writing {
            return Poll::Ready(());
        }
        inside.waker = Some(cx.waker().clone());
        Poll::Pending
    }
}
