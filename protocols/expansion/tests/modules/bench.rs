// SPDX-License-Identifier: GPL-3.0-only

//! Our two sides, joined by two wires that take their time, and that someone pulls at.

use std::collections::VecDeque;

use oxiflipper_expansion::{Control, FIRST_SPEED, Module, ModuleOrder, Status};

use crate::flipper::{Did, Flipper, Sessions};

/// What goes wrong on the way.
#[derive(Clone, Copy, Debug)]
pub enum Damage {
    Lost,
    Doubled,
    Flipped(u8),
    /// The port hears half a byte.
    Noise,
}

/// One way of the line. Times are in microseconds.
struct Wire {
    /// How fast bytes go in, and when the last one is out.
    speed: u32,
    free_at: u64,
    /// How fast the other end listens, and since when. It changes once what it sent itself is out.
    heard_at: VecDeque<(u64, u32)>,
    /// The time of the end of each byte, how fast it went in, and what it is. None is noise.
    bytes: VecDeque<(u64, u32, Option<u8>)>,
    /// A port that listened was woken up by the start of the first of them.
    is_a_call: bool,
}

impl Wire {
    fn new() -> Self {
        Self {
            speed: 9_600,
            free_at: 0,
            heard_at: VecDeque::from([(0, 9_600)]),
            bytes: VecDeque::new(),
            is_a_call: false,
        }
    }

    fn send(&mut self, now: u64, byte: Option<u8>) {
        self.free_at = self.free_at.max(now) + byte_time(self.speed);
        self.bytes.push_back((self.free_at, self.speed, byte));
    }

    /// The time at which the line goes down for the first of them.
    fn starts_at(&self) -> Option<u64> {
        self.bytes.front().map(|(at, speed, _)| at - byte_time(*speed))
    }

    fn arrives_at(&self) -> Option<u64> {
        self.bytes.front().map(|(at, ..)| *at)
    }

    /// The byte that arrives, as a port hears it that may listen at another speed.
    fn arrive(&mut self) -> Option<u8> {
        let (at, sent, byte) = self.bytes.pop_front().expect("something arrives");
        while self.heard_at.get(1).is_some_and(|(since, _)| *since <= at) {
            self.heard_at.pop_front();
        }
        byte.filter(|_| self.heard_at[0].1 == sent)
    }
}

/// Ten bits, in microseconds.
fn byte_time(speed: u32) -> u64 {
    10_000_000 / u64::from(speed)
}

/// A Flipper and a module, whose program switches the 5 V on and opens a session.
pub struct Bench<S> {
    pub flipper: Flipper<S>,
    pub module: Module,
    to_flipper: Wire,
    to_module: Wire,
    pub now: u64,
    /// By the number of the byte, of all that go over both wires.
    pub damage: Vec<(usize, Damage)>,
    pub sent: usize,
    pub is_plugged: bool,
    /// A module that is back asks for the 5 V again, and does not count on still having them.
    pub asks_again: bool,
    has_asked: bool,
    /// The Flipper changes the speed of its port until then, and the protocol lets nobody speak.
    quiet_until: u64,
    pub is_open: bool,
    /// It says a message every 20 ms, from this time on.
    chats_at: Option<u64>,
    messages: u8,
    /// What it still has to say, and what it said and heard in this session.
    pub says: VecDeque<u8>,
    pub said: Vec<u8>,
    pub heard: Vec<u8>,
}

impl<S: Sessions> Bench<S> {
    pub fn new(sessions: S, speeds: &'static [u32]) -> Self {
        let mut bench = Self {
            flipper: Flipper::new(sessions),
            module: Module::new(speeds),
            to_flipper: Wire::new(),
            to_module: Wire::new(),
            now: 0,
            damage: Vec::new(),
            sent: 0,
            is_plugged: true,
            asks_again: true,
            has_asked: false,
            quiet_until: 0,
            is_open: false,
            chats_at: None,
            messages: 0,
            says: VecDeque::new(),
            said: Vec::new(),
            heard: Vec::new(),
        };
        bench.settle();
        bench
    }

    pub fn that_chats(self) -> Self {
        Self { chats_at: Some(0), ..self }
    }

    fn put(&mut self, to_flipper: bool, byte: u8) {
        self.sent += 1;
        if !self.is_plugged {
            return;
        }
        let damage = self.damage.iter().find(|(number, _)| *number == self.sent).map(|(_, damage)| *damage);
        let wire = if to_flipper { &mut self.to_flipper } else { &mut self.to_module };
        match damage {
            None => wire.send(self.now, Some(byte)),
            Some(Damage::Lost) => {}
            Some(Damage::Doubled) => {
                wire.send(self.now, Some(byte));
                wire.send(self.now, Some(byte));
            }
            Some(Damage::Flipped(bit)) => wire.send(self.now, Some(byte ^ 1 << bit)),
            Some(Damage::Noise) => wire.send(self.now, None),
        }
    }

    /// Does all that both have to do now.
    pub fn settle(&mut self) {
        let now = self.now / 1_000;
        self.flipper.now = now;
        self.flipper.settle();
        let news: Vec<Did> = self.flipper.did[self.flipper.seen..].iter().map(|(_, did)| did.clone()).collect();
        for did in news {
            match did {
                Did::Sent(packet) => packet.iter().for_each(|&byte| self.put(false, byte)),
                Did::Speed(speed) => {
                    self.to_module.speed = speed;
                    self.to_flipper.heard_at.push_back((self.to_module.free_at.max(self.now), speed));
                }
                _ => {}
            }
        }
        self.flipper.seen = self.flipper.did.len();

        loop {
            while let Some(order) = self.module.next(now) {
                self.carry_out(order);
            }
            let heard = self.module.heard().to_vec();
            if !heard.is_empty() {
                self.module.took(heard.len(), now);
                self.heard.extend(heard);
                continue;
            }
            let mut said = Vec::new();
            self.module.say(now, |room| {
                said = self.says.drain(..room.len().min(self.says.len())).collect();
                room[..said.len()].copy_from_slice(&said);
                said.len()
            });
            if said.is_empty() {
                break;
            }
            self.said.extend(said);
        }
    }

    fn carry_out(&mut self, order: ModuleOrder) {
        match order {
            ModuleOrder::Speed(speed) => {
                self.to_flipper.speed = speed;
                // It hears the first speed as soon as it is called.
                self.quiet_until = if speed == FIRST_SPEED { 0 } else { self.now + 25_000 };
                self.to_module.heard_at.push_back((self.to_flipper.free_at.max(self.now), speed));
            }
            ModuleOrder::Call => self.put(true, 0xF0),
            ModuleOrder::Send(packet) => {
                assert!(self.now >= self.quiet_until, "it speaks too early");
                packet.iter().for_each(|&byte| self.put(true, byte));
            }
            ModuleOrder::Connected if self.asks_again || !self.has_asked => self.ask(Control::PowerOn),
            ModuleOrder::Connected => self.ask(Control::OpenSession),
            // The Flipper does what it is asked for, so if it says no, that is a yes that broke on the way.
            ModuleOrder::Answered(control, Status::Failed | Status::WrongSpeed) => self.ask(control),
            ModuleOrder::Answered(Control::OpenSession, Status::Done) => {
                self.is_open = true;
                self.chats_at = self.chats_at.map(|_| self.now);
                self.said.clear();
                self.heard.clear();
            }
            ModuleOrder::Answered(_, Status::Done) => {
                self.has_asked = true;
                self.ask(Control::OpenSession);
            }
            ModuleOrder::Lost(_) => {
                self.is_open = false;
                self.says.clear();
            }
        }
    }

    fn ask(&mut self, control: Control) {
        self.module.ask(control, self.now / 1_000).expect("nothing else was asked");
    }

    /// Lets the time go by, in milliseconds.
    pub fn wait(&mut self, time: u64) {
        let until = self.now + time * 1_000;
        loop {
            let chats_at = self.chats_at.filter(|_| self.is_open).unwrap_or(u64::MAX);
            let flipper_wakes = self.flipper.host.wakes_at().map_or(u64::MAX, |at| at * 1_000);
            let module_wakes = self.module.wakes_at().map_or(u64::MAX, |at| at * 1_000);
            let is_heard = !self.flipper.is_listening() || self.to_flipper.is_a_call;
            let calls_at = self.to_flipper.starts_at().filter(|_| !is_heard).unwrap_or(u64::MAX);
            let at_flipper = self.to_flipper.arrives_at().unwrap_or(u64::MAX);
            let at_module = self.to_module.arrives_at().unwrap_or(u64::MAX);
            let next = chats_at.min(flipper_wakes).min(module_wakes).min(calls_at).min(at_flipper).min(at_module);
            if next > until {
                break;
            }
            self.now = self.now.max(next);
            let now = self.now / 1_000;
            self.flipper.now = now;
            if next == calls_at {
                self.to_flipper.is_a_call = true;
                self.flipper.called();
            } else if next == at_flipper {
                let was_a_call = std::mem::take(&mut self.to_flipper.is_a_call);
                match self.to_flipper.arrive() {
                    _ if self.flipper.is_listening() => {}
                    Some(byte) if !was_a_call => self.flipper.hears(&[byte]),
                    // The port opened in the middle of the byte that called.
                    _ => self.flipper.hears_noise(),
                }
            } else if next == at_module {
                match self.to_module.arrive() {
                    Some(byte) => assert_eq!(self.module.feed(&[byte], now), 1, "a module that takes all at once"),
                    None => self.module.line_error(now),
                }
            } else if next == chats_at {
                self.chats_at = Some(chats_at + 20_000);
                self.messages = self.messages.wrapping_add(1);
                // Its length, and then that many bytes.
                let length = self.messages % 0x80;
                self.says.push_back(length);
                self.says.extend((0..length).map(|place| place ^ self.messages));
            } else {
                self.flipper.host.tick(now);
                self.module.tick(now);
            }
            self.settle();
        }
        self.now = until;
    }

    pub fn did(&self) -> impl DoubleEndedIterator<Item = &Did> {
        self.flipper.did.iter().map(|(_, did)| did)
    }

    /// How many times in its life the Flipper was connected.
    pub fn connected(&self) -> usize {
        self.did().filter(|did| **did == Did::Connected).count()
    }
}
