// SPDX-License-Identifier: GPL-3.0-only

//! Our two sides, joined by two wires that take their time, and that someone pulls at.

use std::collections::VecDeque;

use oxiflipper_expansion::{Control, End, Host, Module, ModuleOrder, Port, Power, Status};
use proptest::prelude::*;

use crate::flipper::{Did, Flipper, Sessions};

/// Says back what it hears.
#[derive(Default)]
struct Echo(VecDeque<u8>);

impl Sessions for Echo {
    fn open(&mut self) -> bool {
        true
    }

    fn close(&mut self) {
        self.0.clear();
    }

    fn take(&mut self, bytes: &[u8]) -> usize {
        // It has less room than a frame can carry.
        let taken = bytes.len().min(100 - self.0.len());
        self.0.extend(&bytes[..taken]);
        taken
    }

    fn give(&mut self, room: &mut [u8]) -> usize {
        let length = room.len().min(self.0.len());
        for (place, byte) in room.iter_mut().zip(self.0.drain(..length)) {
            *place = byte;
        }
        length
    }
}

/// What goes wrong on the way.
#[derive(Clone, Copy, Debug)]
enum Damage {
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
}

impl Wire {
    fn new() -> Self {
        Self { speed: 9_600, free_at: 0, heard_at: VecDeque::from([(0, 9_600)]), bytes: VecDeque::new() }
    }

    fn send(&mut self, now: u64, byte: Option<u8>) {
        self.free_at = self.free_at.max(now) + 10_000_000 / u64::from(self.speed);
        self.bytes.push_back((self.free_at, self.speed, byte));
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

/// A Flipper and a module, whose program switches the 5 V on, opens a session, and says a message every 20 ms.
struct Bench {
    flipper: Flipper<Echo>,
    module: Module,
    to_flipper: Wire,
    to_module: Wire,
    now: u64,
    /// By the number of the byte, of all that go over both wires.
    damage: Vec<(usize, Damage)>,
    sent: usize,
    is_plugged: bool,
    is_open: bool,
    says_at: u64,
    messages: u8,
    says: VecDeque<u8>,
    said: Vec<u8>,
    echoed: Vec<u8>,
}

impl Bench {
    fn new(speeds: &'static [u32]) -> Self {
        let mut bench = Self {
            flipper: Flipper::new(Echo::default()),
            module: Module::new(speeds),
            to_flipper: Wire::new(),
            to_module: Wire::new(),
            now: 0,
            damage: Vec::new(),
            sent: 0,
            is_plugged: true,
            is_open: false,
            says_at: 0,
            messages: 0,
            says: VecDeque::new(),
            said: Vec::new(),
            echoed: Vec::new(),
        };
        bench.settle();
        bench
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
    fn settle(&mut self) {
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
                self.echoed.extend(heard);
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
                self.to_module.heard_at.push_back((self.to_flipper.free_at.max(self.now), speed));
            }
            ModuleOrder::Call => self.put(true, 0xF0),
            ModuleOrder::Send(packet) => packet.iter().for_each(|&byte| self.put(true, byte)),
            ModuleOrder::Connected => self.ask(Control::PowerOn),
            // The Flipper does what it is asked for, so if it says no, that is a yes that broke on the way.
            ModuleOrder::Answered(control, Status::Failed | Status::WrongSpeed) => self.ask(control),
            ModuleOrder::Answered(Control::OpenSession, Status::Done) => {
                self.is_open = true;
                self.says_at = self.now;
                self.said.clear();
                self.echoed.clear();
            }
            ModuleOrder::Answered(_, Status::Done) => self.ask(Control::OpenSession),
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
    fn wait(&mut self, time: u64) {
        let until = self.now + time * 1_000;
        loop {
            let says_at = if self.is_open { self.says_at } else { u64::MAX };
            let flipper_wakes = self.flipper.host.wakes_at().map_or(u64::MAX, |at| at * 1_000);
            let module_wakes = self.module.wakes_at().map_or(u64::MAX, |at| at * 1_000);
            let at_flipper = self.to_flipper.arrives_at().unwrap_or(u64::MAX);
            let at_module = self.to_module.arrives_at().unwrap_or(u64::MAX);
            let next = says_at.min(flipper_wakes).min(module_wakes).min(at_flipper).min(at_module);
            if next > until {
                break;
            }
            self.now = self.now.max(next);
            let now = self.now / 1_000;
            self.flipper.now = now;
            if next == at_flipper {
                match (self.flipper.is_listening(), self.to_flipper.arrive()) {
                    // Whatever comes, the line goes down.
                    (true, _) => self.flipper.called(),
                    (false, Some(byte)) => self.flipper.hears(&[byte]),
                    (false, None) => self.flipper.hears_noise(),
                }
            } else if next == at_module {
                match self.to_module.arrive() {
                    Some(byte) => assert_eq!(self.module.feed(&[byte], now), 1, "a module that takes all at once"),
                    None => self.module.line_error(now),
                }
            } else if next == says_at {
                self.says_at += 20_000;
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

    fn did(&self) -> impl DoubleEndedIterator<Item = &Did> {
        self.flipper.did.iter().map(|(_, did)| did)
    }

    /// How many times in its life the Flipper was connected.
    fn connected(&self) -> usize {
        self.did().filter(|did| **did == Did::Connected).count()
    }
}

/// Whatever happened, the parts of the device that the module had were given to it and taken back in turn.
fn assert_in_turn(bench: &Bench) {
    let (mut is_connected, mut is_open) = (false, false);
    for did in bench.did() {
        match did {
            Did::Connected => assert!(!std::mem::replace(&mut is_connected, true)),
            Did::Gone(_) => assert!(std::mem::take(&mut is_connected) && !is_open),
            Did::Opened => assert!(is_connected && !std::mem::replace(&mut is_open, true)),
            Did::Closed => assert!(std::mem::take(&mut is_open)),
            Did::Heard(_) => assert!(is_open),
            Did::Power(Power::On | Power::Off) => assert!(is_connected),
            _ => {}
        }
    }
}

#[test]
fn all_that_is_said_comes_back_at_every_speed() {
    for speeds in [&[9_600][..], &[115_200], &[230_400], &[921_600], &[4_000_000]] {
        let mut bench = Bench::new(speeds);
        bench.wait(20_000);
        assert_eq!(bench.connected(), 1, "{speeds:?}");
        // The line is slower than the program at 9600, so some of it is still on the way.
        assert!(bench.echoed.len() > 9_000, "{speeds:?}: {}", bench.echoed.len());
        assert_eq!(bench.echoed, bench.said[..bench.echoed.len()], "{speeds:?}");
    }
}

#[test]
fn a_module_that_is_too_fast_asks_for_less() {
    let mut bench = Bench::new(&[12_000_000, 921_600]);
    bench.wait(1_000);
    let speeds: Vec<&Did> = bench.did().filter(|did| matches!(did, Did::Speed(_))).collect();
    assert_eq!(speeds, [&Did::Speed(9_600), &Did::Speed(921_600)]);
    assert!(bench.is_open);
}

#[test]
fn a_module_that_is_pulled_out_takes_nothing_with_it() {
    let mut bench = Bench::new(&[921_600]);
    bench.wait(1_000);
    let before = bench.flipper.did.len();
    bench.is_plugged = false;
    bench.wait(500);
    let ending = |bench: &Bench| -> Vec<Did> {
        let after = bench.flipper.did[before..].iter().map(|(_, did)| did.clone());
        after.filter(|did| !matches!(did, Did::Sent(_) | Did::Heard(_))).collect()
    };
    assert_eq!(ending(&bench), [Did::Closed, Did::Gone(End::Silent), Did::Listens]);
    // A module that only lost its breath finds the 5 V as it left them. This one does not come back.
    bench.wait(3_000);
    assert_eq!(ending(&bench)[3..], [Did::Power(Power::AsBefore)]);

    bench.is_plugged = true;
    bench.wait(1_000);
    assert!(bench.is_open);
}

#[test]
fn the_port_is_for_whoever_the_person_says() {
    let mut bench = Bench::new(&[921_600]);
    let mut since = 0;
    // What became of the module and of the port in a second and a half.
    let mut after = |bench: &mut Bench, change: fn(&mut Host, u64)| -> Vec<Did> {
        change(&mut bench.flipper.host, bench.now / 1_000);
        bench.settle();
        bench.wait(1_500);
        let news = bench.flipper.did[since..].iter().map(|(_, did)| did.clone());
        since = bench.flipper.did.len();
        news.filter(|did| matches!(did, Did::Listens | Did::Frees | Did::Connected | Did::Closed | Did::Gone(_)))
            .collect()
    };
    let gone = [Did::Closed, Did::Gone(End::PortTaken)];
    assert_eq!(after(&mut bench, |_, _| {}), [Did::Listens, Did::Connected]);
    // A GPS needs it. The module calls all the time, and nobody listens.
    assert_eq!(after(&mut bench, |host, now| host.lend(now)), [&gone[..], &[Did::Frees]].concat());
    assert_eq!(after(&mut bench, |host, _| host.take_back()), [Did::Listens, Did::Connected]);
    // The same choice again is none.
    assert_eq!(after(&mut bench, |host, now| host.listen(Some(Port::Usart), now)), []);
    assert_eq!(after(&mut bench, |host, now| host.listen(None, now)), [&gone[..], &[Did::Frees]].concat());
    assert_eq!(after(&mut bench, |host, now| host.listen(Some(Port::Lpuart), now)), [Did::Listens, Did::Connected]);
}

fn damage() -> impl Strategy<Value = (usize, Damage)> {
    let kind = prop_oneof![
        Just(Damage::Lost),
        Just(Damage::Doubled),
        (0..8u8).prop_map(Damage::Flipped),
        Just(Damage::Noise),
    ];
    (1..4_000usize, kind)
}

proptest! {
    #[test]
    fn a_connection_that_breaks_comes_back(
        damage in prop::collection::vec(damage(), 0..12),
        pulled in prop::collection::vec((0..2_000u64, 0..900u64), 0..3),
    ) {
        let mut bench = Bench::new(&[921_600]);
        bench.damage = damage;
        for (plugged, unplugged) in pulled {
            bench.wait(plugged);
            bench.is_plugged = false;
            bench.wait(unplugged);
            bench.is_plugged = true;
        }
        while bench.sent < 4_000 {
            bench.wait(500);
        }
        bench.wait(2_000);
        prop_assert!(bench.is_open && bench.flipper.host.is_connected());
        let echoed = bench.echoed.len();
        bench.wait(1_000);
        prop_assert!(bench.echoed.len() > echoed + 1_000);

        bench.is_plugged = false;
        bench.wait(3_000);
        let power = bench.did().rfind(|did| matches!(did, Did::Power(_)));
        prop_assert_eq!(power, Some(&Did::Power(Power::AsBefore)));
        prop_assert!(!bench.flipper.host.is_connected());
        assert_in_turn(&bench);
    }

    #[test]
    fn no_bytes_do_harm(pieces in prop::collection::vec((0..300u64, prop::collection::vec(0..7u8, 0..20)), 0..40)) {
        let mut flipper = Flipper::new(Echo::default());
        let mut module = Module::new(&[921_600]);
        for (time, bytes) in pieces {
            flipper.wait(flipper.now + time);
            if flipper.is_listening() {
                flipper.called();
                flipper.wait(flipper.now + 3);
                flipper.hears(&[3, 0, 0x10, 0x0E, 0, 0x1D]);
            }
            flipper.hears(&bytes);
            module.tick(flipper.now);
            let mut left = &bytes[..];
            while !left.is_empty() {
                while module.next(flipper.now).is_some() {}
                module.took(module.heard().len(), flipper.now);
                left = &left[module.feed(left, flipper.now)..];
            }
        }
        flipper.wait(flipper.now + 3_000);
        prop_assert!(!flipper.host.is_connected());
    }
}
