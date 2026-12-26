// SPDX-License-Identifier: GPL-3.0-only

use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;
use std::task::{Context, Poll};

use oxiflipper_ports::{self as ports, CableLost, Clock as _, NoComputer, User, WakerSlot};

use crate::Clock;

type Packet = [u8; 64];

/// How long a computer takes to find a key that is new to it, in milliseconds. On the device half a second of it is the
/// pause between what was on the cable before and the key.
const FINDS_IT: u64 = 800;
/// How long the driver waits for a program that takes a packet.
const LISTENS_WITHIN: u64 = 500;

/// The cable, for a device that is a key to log in. A test is the computer at its other end.
#[derive(Clone)]
pub struct Cable(Rc<RefCell<Plug>>);

struct Plug {
    clock: Clock,
    has_computer: bool,
    /// A job began and did not end, whether it still has the cable or not.
    is_started: bool,
    is_key: bool,
    /// When the computer that is there knows the key.
    finds_at: u64,
    /// Whoever answers knows of this computer, and not only of the one before.
    is_known: bool,
    is_deaf: bool,
    /// Until when a packet waits for a program that is not there.
    waits_until: Option<u64>,
    user: Option<User>,
    to_key: VecDeque<Packet>,
    from_key: Vec<Packet>,
    waiting: WakerSlot,
}

impl Cable {
    pub(crate) fn new(clock: Clock) -> Self {
        Self(Rc::new(RefCell::new(Plug {
            clock,
            has_computer: false,
            is_started: false,
            is_key: false,
            finds_at: 0,
            is_known: false,
            is_deaf: false,
            waits_until: None,
            user: None,
            to_key: VecDeque::new(),
            from_key: Vec::new(),
            waiting: WakerSlot::new(),
        })))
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
        plug.starts_over();
    }

    /// A program uses it, until somebody takes it.
    pub fn set_user(&self, name: &str) {
        self.0.borrow_mut().user = Some(User::of(name));
    }

    pub fn has_user(&self) -> bool {
        self.0.borrow().user.is_some()
    }

    /// Something else of the device gets the cable, also when it was a key.
    pub fn take_over(&self, name: &str) {
        let mut plug = self.0.borrow_mut();
        (plug.is_key, plug.user) = (false, Some(User::of(name)));
        plug.starts_over();
    }

    /// Whether no program at the computer takes what the key sends.
    pub fn set_deaf(&self, is_deaf: bool) {
        self.0.borrow_mut().is_deaf = is_deaf;
    }

    /// Whether the device is a key on the cable.
    pub fn is_key(&self) -> bool {
        self.0.borrow().is_key
    }

    /// The computer sends this. Nobody gets it when there is no key, or when the computer did not find it yet.
    pub fn send(&self, packets: impl IntoIterator<Item = Packet>) {
        let mut plug = self.0.borrow_mut();
        if plug.is_here() {
            plug.to_key.extend(packets);
            plug.waiting.wake();
        }
    }

    /// What the computer got since the last time.
    pub fn take(&self) -> Vec<Packet> {
        std::mem::take(&mut self.0.borrow_mut().from_key)
    }
}

impl Plug {
    fn starts_over(&mut self) {
        self.finds_at = self.clock.time() + FINDS_IT;
        (self.is_known, self.waits_until) = (false, None);
        self.to_key.clear();
        self.waiting.wake();
    }

    fn is_here(&self) -> bool {
        self.has_computer && self.is_key && self.clock.time() >= self.finds_at
    }
}

impl ports::KeyCable for Cable {
    fn user(&self) -> Option<User> {
        self.0.borrow().user.clone()
    }

    fn has_cable(&self) -> bool {
        self.0.borrow().has_computer
    }

    fn start(&mut self) {
        let mut plug = self.0.borrow_mut();
        assert!(!plug.is_started, "it is a key already");
        (plug.is_started, plug.is_key, plug.user) = (true, true, None);
        plug.starts_over();
    }

    fn poll_lost(&mut self, cx: &mut Context<'_>) -> Poll<CableLost> {
        let plug = self.0.borrow();
        if !plug.is_key {
            return Poll::Ready(CableLost::Taken(plug.user.clone().expect("whoever took it has a name")));
        }
        plug.waiting.register(cx.waker());
        Poll::Pending
    }

    fn poll_change(&mut self, cx: &mut Context<'_>, is_here: bool) -> Poll<()> {
        let mut plug = self.0.borrow_mut();
        if is_here && !plug.is_known {
            return Poll::Ready(());
        }
        if !is_here && plug.is_here() {
            plug.is_known = true;
            return Poll::Ready(());
        }
        plug.waiting.register(cx.waker());
        if plug.has_computer && plug.is_key {
            // It is not here yet, or known already.
            let _: Poll<()> = plug.clock.poll_until(cx, plug.finds_at);
        }
        Poll::Pending
    }

    fn poll_read(&mut self, cx: &mut Context<'_>) -> Poll<Packet> {
        let mut plug = self.0.borrow_mut();
        assert!(plug.is_started, "nobody started it");
        if plug.is_known
            && let Some(packet) = plug.to_key.pop_front()
        {
            return Poll::Ready(packet);
        }
        plug.waiting.register(cx.waker());
        Poll::Pending
    }

    fn poll_write(&mut self, cx: &mut Context<'_>, packet: &Packet) -> Poll<Result<(), NoComputer>> {
        let sent = self.poll_sent(cx);
        if sent == Poll::Ready(Ok(())) {
            let mut plug = self.0.borrow_mut();
            if plug.is_deaf {
                plug.waits_until = Some(plug.clock.time() + LISTENS_WITHIN);
            } else {
                plug.from_key.push(*packet);
            }
        }
        sent
    }

    fn poll_sent(&mut self, cx: &mut Context<'_>) -> Poll<Result<(), NoComputer>> {
        let mut plug = self.0.borrow_mut();
        assert!(plug.is_started, "nobody started it");
        if !plug.is_known {
            return Poll::Ready(Err(NoComputer));
        }
        let Some(until) = plug.waits_until else { return Poll::Ready(Ok(())) };
        plug.waiting.register(cx.waker());
        let is_over = plug.clock.poll_until(cx, until);
        is_over.map(|()| {
            plug.waits_until = None;
            Err(NoComputer)
        })
    }

    fn rest(&mut self) {
        let mut plug = self.0.borrow_mut();
        (plug.is_started, plug.is_key) = (false, false);
        plug.starts_over();
    }
}
