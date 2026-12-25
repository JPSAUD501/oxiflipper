// SPDX-License-Identifier: GPL-3.0-only

use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;
use std::task::{Context, Poll};

use oxiflipper_ports::{self as ports, NoComputer, User, WakerSlot};

type Packet = [u8; 64];

/// The cable, for a device that is a key to log in. A test is the computer at its other end.
#[derive(Clone, Default)]
pub struct Cable(Rc<RefCell<Plug>>);

#[derive(Default)]
struct Plug {
    has_computer: bool,
    is_key: bool,
    user: Option<User>,
    to_key: VecDeque<Packet>,
    from_key: Vec<Packet>,
    waiting: WakerSlot,
}

impl Cable {
    pub(crate) fn new() -> Self {
        Self::default()
    }

    pub fn plug_in(&self) {
        self.change(true);
    }

    pub fn pull_out(&self) {
        self.change(false);
    }

    fn change(&self, has_computer: bool) {
        let mut plug = self.0.borrow_mut();
        plug.has_computer = has_computer;
        plug.to_key.clear();
        plug.waiting.wake();
    }

    /// A program uses it, until somebody takes it.
    pub fn set_user(&self, name: &str) {
        self.0.borrow_mut().user = Some(User::of(name));
    }

    pub fn has_user(&self) -> bool {
        self.0.borrow().user.is_some()
    }

    /// Whether the computer sees a key.
    pub fn is_key(&self) -> bool {
        self.0.borrow().is_key
    }

    /// The computer sends this. Nobody gets it when there is no key.
    pub fn send(&self, packets: impl IntoIterator<Item = Packet>) {
        let mut plug = self.0.borrow_mut();
        if plug.has_computer && plug.is_key {
            plug.to_key.extend(packets);
            plug.waiting.wake();
        }
    }

    /// What the computer got since the last time.
    pub fn take(&self) -> Vec<Packet> {
        std::mem::take(&mut self.0.borrow_mut().from_key)
    }
}

impl ports::KeyCable for Cable {
    fn user(&self) -> Option<User> {
        self.0.borrow().user.clone()
    }

    fn start(&mut self) {
        let mut plug = self.0.borrow_mut();
        assert!(!plug.is_key, "it is a key already");
        (plug.is_key, plug.user) = (true, None);
    }

    fn poll_change(&mut self, cx: &mut Context<'_>, is_here: bool) -> Poll<()> {
        let plug = self.0.borrow();
        if plug.has_computer != is_here {
            return Poll::Ready(());
        }
        plug.waiting.register(cx.waker());
        Poll::Pending
    }

    fn poll_read(&mut self, cx: &mut Context<'_>) -> Poll<Packet> {
        let mut plug = self.0.borrow_mut();
        assert!(plug.is_key, "nobody started it");
        if let Some(packet) = plug.to_key.pop_front() {
            return Poll::Ready(packet);
        }
        plug.waiting.register(cx.waker());
        Poll::Pending
    }

    fn poll_write(&mut self, cx: &mut Context<'_>, packet: &Packet) -> Poll<Result<(), NoComputer>> {
        let sent = self.poll_sent(cx);
        if sent == Poll::Ready(Ok(())) {
            self.0.borrow_mut().from_key.push(*packet);
        }
        sent
    }

    fn poll_sent(&mut self, _: &mut Context<'_>) -> Poll<Result<(), NoComputer>> {
        let plug = self.0.borrow();
        assert!(plug.is_key, "nobody started it");
        Poll::Ready(if plug.has_computer { Ok(()) } else { Err(NoComputer) })
    }

    fn rest(&mut self) {
        let mut plug = self.0.borrow_mut();
        plug.is_key = false;
        plug.to_key.clear();
    }
}
