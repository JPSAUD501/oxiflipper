// SPDX-License-Identifier: GPL-3.0-only

//! What the driver of a real port does with a [`Host`], for a test.

use std::collections::VecDeque;

use oxiflipper_expansion::{End, Host, Order, Port, PortUse, Power};

/// What a session is for the module: bytes go in, and bytes come out.
pub trait Sessions {
    /// False when there is no place for one more.
    fn open(&mut self) -> bool;
    fn close(&mut self);
    /// Takes bytes, and says how many.
    fn take(&mut self, bytes: &[u8]) -> usize;
    /// Fills the room with what it has to say, and gives the length.
    fn give(&mut self, room: &mut [u8]) -> usize;
}

#[derive(Clone, Debug, PartialEq)]
pub enum Did {
    /// It waits for a call, as it does at first and after each end.
    Listens,
    /// The port is for others.
    Frees,
    Speed(u32),
    Sent(Vec<u8>),
    Power(Power),
    Connected,
    Opened,
    Closed,
    Heard(Vec<u8>),
    Gone(End),
}

pub struct Flipper<S> {
    pub host: Host,
    pub sessions: S,
    pub now: u64,
    /// Each with its time.
    pub did: Vec<(u64, Did)>,
    /// How many of those a test looked at.
    pub seen: usize,
    /// What the port got and the host did not take yet.
    inbox: VecDeque<u8>,
}

impl<S: Sessions> Flipper<S> {
    pub fn new(sessions: S) -> Self {
        let mut flipper = Self {
            host: Host::new(Some(Port::Usart)),
            sessions,
            now: 0,
            did: Vec::new(),
            seen: 0,
            inbox: VecDeque::new(),
        };
        flipper.settle();
        flipper
    }

    pub fn is_listening(&self) -> bool {
        let port = self.did.iter().rev().find(|(_, did)| matches!(did, Did::Listens | Did::Frees | Did::Speed(_)));
        matches!(port, Some((_, Did::Listens)))
    }

    pub fn called(&mut self) {
        self.host.called(self.now);
        self.settle();
    }

    pub fn hears(&mut self, bytes: &[u8]) {
        self.inbox.extend(bytes);
        self.settle();
    }

    pub fn hears_noise(&mut self) {
        self.host.line_error(self.now);
        self.settle();
    }

    /// Lets the time go by, and stops wherever the host wants to wake up. What comes at `until` comes before that.
    pub fn wait(&mut self, until: u64) {
        while let Some(at) = self.host.wakes_at().filter(|at| *at < until) {
            self.now = self.now.max(at);
            self.host.tick(self.now);
            self.settle();
        }
        self.now = until;
    }

    /// Does all that there is to do now.
    pub fn settle(&mut self) {
        loop {
            while let Some(order) = self.host.next(self.now) {
                self.carry_out(order);
            }
            let heard = self.host.heard();
            let taken = self.sessions.take(heard);
            if taken > 0 {
                self.did.push((self.now, Did::Heard(heard[..taken].to_vec())));
                self.host.took(taken, self.now);
                continue;
            }
            let mut said = 0;
            self.host.say(self.now, |room| {
                said = self.sessions.give(room);
                said
            });
            let fed = self.host.feed(self.inbox.make_contiguous(), self.now);
            self.inbox.drain(..fed);
            if fed + said == 0 {
                break;
            }
        }
    }

    fn carry_out(&mut self, order: Order) {
        let did = match order {
            Order::Port(PortUse::Speak { speed, .. }) => Did::Speed(speed),
            Order::Port(PortUse::Listen(_)) => {
                self.inbox.clear();
                Did::Listens
            }
            Order::Port(PortUse::Free) => Did::Frees,
            Order::Send(packet) => Did::Sent(packet.to_vec()),
            Order::Power(power) => Did::Power(power),
            Order::Connected => Did::Connected,
            Order::OpenSession => {
                let is_open = self.sessions.open();
                self.host.opened(is_open, self.now);
                if !is_open {
                    return;
                }
                Did::Opened
            }
            Order::CloseSession => {
                self.sessions.close();
                Did::Closed
            }
            Order::Gone(end) => Did::Gone(end),
        };
        self.did.push((self.now, did));
    }
}
