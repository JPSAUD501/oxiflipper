// SPDX-License-Identifier: GPL-3.0-only

//! A key on the wire, with interrupts that come late or come once for two edges.

use oxiflipper_edges::{Action, Contact, Course, Hold, Key, PER_MICRO, Responder, Slot};

/// Says that it is there after a reset, and then these bits.
struct Bits {
    bits: Vec<bool>,
    lows: Vec<u32>,
    is_fast: bool,
}

impl Key for Bits {
    fn answer(&self) -> Option<u32> {
        // The first two times that the wire falls are the reset and the key's own word that it is there.
        let bit = self.lows.len().checked_sub(2).and_then(|at| self.bits.get(at));
        (bit == Some(&false)).then_some(if self.is_fast { 3 } else { 30 })
    }

    fn is_fast(&self) -> bool {
        self.is_fast
    }

    fn missed(&mut self) {}

    fn rose(&mut self, low: u32) -> Option<Hold> {
        self.lows.push(low);
        if self.is_fast {
            return (low > 40).then_some(Hold { after: 2, low: 10 });
        }
        (low > 400).then_some(Hold { after: 20, low: 100 })
    }
}

fn after_reset(bits: &[bool]) -> Responder<Bits> {
    let mut key = Responder::new(Bits { bits: bits.into(), lows: vec![], is_fast: false });
    assert_eq!(key.moved(false, 0), Action::None);
    assert_eq!(key.moved(true, 480 * PER_MICRO), Action::Wait(20));
    assert_eq!(key.ring(), Action::Pull(100));
    assert_eq!(key.moved(false, 500 * PER_MICRO), Action::None);
    assert_eq!(key.ring(), Action::LetGo);
    assert_eq!(key.moved(true, 600 * PER_MICRO), Action::None);
    key
}

#[test]
fn a_reader_gets_the_answer_when_the_wire_falls() {
    let mut key = after_reset(&[false, true]);
    assert_eq!(key.moved(false, 1000 * PER_MICRO), Action::Pull(30));
    assert_eq!(key.ring(), Action::LetGo);
    assert_eq!(key.moved(true, 1031 * PER_MICRO), Action::None);
    assert_eq!(key.moved(false, 1080 * PER_MICRO), Action::None);
    assert_eq!(key.moved(true, 1086 * PER_MICRO), Action::None);
    assert_eq!(key.key().lows, [480, 100, 31, 6]);
}

#[test]
fn two_edges_in_one_interrupt_are_still_two() {
    // The reader let go before anybody looked, and still waits for the answer.
    let mut key = after_reset(&[true, false]);
    assert_eq!(key.moved(true, 1000 * PER_MICRO), Action::None);
    assert_eq!(key.moved(true, 1070 * PER_MICRO), Action::Pull(30));
    assert_eq!(key.moved(false, 1071 * PER_MICRO), Action::None);
    assert_eq!(key.ring(), Action::LetGo);
    assert_eq!(key.moved(true, 1101 * PER_MICRO), Action::None);
    assert_eq!(key.key().lows, [480, 100, 1, 31]);

    // It let go and pulled again.
    let mut key = after_reset(&[true, false]);
    assert_eq!(key.moved(false, 1000 * PER_MICRO), Action::None);
    assert_eq!(key.moved(false, 1061 * PER_MICRO), Action::Pull(30));
    assert_eq!(key.key().lows, [480, 100, 61]);
}

#[test]
fn a_timer_does_every_slot_in_order() {
    let course = |low, look, rest| {
        let Course { let_go, look, end, left } = Slot { low, look, rest }.course();
        (let_go, look, end, left)
    };
    // A bit that is read, at regular speed and at overdrive speed, and a reset.
    assert_eq!(course(9, Some(9), 55), (9, 18, 73, 0));
    assert_eq!(course(1, Some(1), 7), (1, 2, 9, 0));
    assert_eq!(course(480, Some(70), 410), (480, 550, 960, 0));
    // A one that is written, and the pause that a blank needs after it.
    assert_eq!(course(9, None, 50_064), (9, 10, 20_010, 30_064));
    // Only a look, and more than anybody asks for.
    assert_eq!(course(0, Some(0), 2), (1, 2, 4, 0));
    assert_eq!(course(u32::MAX, Some(u32::MAX), 0), (20_000, 40_000, 40_001, 0));
}

/// A reader that goes by the clock, and a wire on which each look takes the key some beats.
struct Line {
    now: u32,
    /// When it pulls and lets go, by turns.
    reader: Vec<u32>,
    seen: usize,
    is_pulled: bool,
    was_high: bool,
    /// When the key pulled and let go, by turns.
    key: Vec<u32>,
}

impl Line {
    fn new(reader: Vec<u32>) -> Self {
        Self { now: 0, reader, seen: 0, is_pulled: false, was_high: true, key: vec![] }
    }

    fn is_low_for_the_reader(&self, at: u32) -> bool {
        self.key.chunks(2).any(|pull| pull[0] <= at && pull.get(1).is_none_or(|end| at < *end))
    }
}

impl Contact for Line {
    fn moved(&mut self) -> Option<bool> {
        self.now += 20;
        let before = self.seen;
        self.seen += self.reader[before..].iter().take_while(|at| **at <= self.now).count();
        let is_high = self.seen.is_multiple_of(2) && !self.is_pulled;
        // A pulse of the reader under a pull of the key moves nothing.
        let has_moved = is_high != self.was_high || (self.seen - before > 1 && !self.is_pulled);
        self.was_high = is_high;
        has_moved.then_some(is_high)
    }

    fn now(&mut self) -> u32 {
        self.now += 4;
        self.now
    }

    fn pull(&mut self) {
        self.now += 20;
        self.is_pulled = true;
        self.key.push(self.now);
    }

    fn let_go(&mut self) {
        self.is_pulled = false;
        self.key.push(self.now);
    }
}

#[test]
fn a_fast_reader_finds_the_answer_two_microseconds_after_it_asks() {
    let bits: Vec<bool> = (0..64).map(|bit| 0x8967_4523_0123_4501_u64 >> bit & 1 == 1).collect();
    let slots: Vec<u32> = (0..64).map(|slot| (170 + 10 * slot) * PER_MICRO).collect();
    let mut wire = Line::new(slots.iter().flat_map(|at| [*at, at + PER_MICRO]).collect());
    let mut key = Responder::new(Bits { bits: bits.clone(), lows: vec![], is_fast: true });
    // The end of a reset of 70 us, which an interrupt saw.
    assert_eq!(key.moved(false, 0_u32.wrapping_sub(70 * PER_MICRO)), Action::None);
    let action = key.moved(true, 0);
    assert_eq!(key.stay(&mut wire, action), Action::None);
    assert!(wire.is_low_for_the_reader(9 * PER_MICRO));
    let read: Vec<bool> = slots.iter().map(|at| !wire.is_low_for_the_reader(at + 2 * PER_MICRO)).collect();
    assert_eq!(read, bits);
}

#[test]
fn a_reader_that_never_stops_does_not_keep_everybody_else_waiting() {
    let slots = 0..200_000_u32;
    let mut wire = Line::new(slots.flat_map(|slot| [slot * 10 * PER_MICRO, (slot * 10 + 1) * PER_MICRO]).collect());
    let mut key = Responder::new(Bits { bits: vec![], lows: vec![], is_fast: true });
    assert_eq!(key.stay(&mut wire, Action::None), Action::Wait(20_000));
    assert!(wire.now < 1_000_000 * PER_MICRO);
    assert!(!key.is_fast());
    assert_eq!(key.ring(), Action::LetGo);
    assert!(key.is_fast());
}
