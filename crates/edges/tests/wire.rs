// SPDX-License-Identifier: GPL-3.0-only

//! A key on the wire, with interrupts that come late or come once for two edges.

use oxiflipper_edges::{Action, Hold, Key, PER_MICRO, Responder, Slot, Step};

/// Says that it is there after a reset, and then these bits.
struct Bits {
    bits: Vec<bool>,
    lows: Vec<u32>,
}

impl Key for Bits {
    fn answer(&self) -> Option<u32> {
        // The first two times that the wire falls are the reset and the key's own word that it is there.
        let bit = self.lows.len().checked_sub(2).and_then(|at| self.bits.get(at));
        (bit == Some(&false)).then_some(30)
    }

    fn rose(&mut self, low: u32) -> Option<Hold> {
        self.lows.push(low);
        (low > 400).then_some(Hold { after: 20, low: 100 })
    }
}

fn after_reset(bits: &[bool]) -> Responder<Bits> {
    let mut key = Responder::new(Bits { bits: bits.into(), lows: vec![] });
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
fn no_slot_keeps_the_interrupts_out_for_long_and_the_exact_part_is_in() {
    // A one, a zero, a bit that is read, and a reset, as upstream has them.
    let one = Slot { low: 9, look: None, rest: 64 };
    let zero = Slot { low: 64, look: None, rest: 14 };
    let bit = Slot { low: 9, look: Some(9), rest: 55 };
    let reset = Slot { low: 480, look: Some(70), rest: 410 };
    assert_eq!([one, zero, bit, reset].map(|slot| slot.alone()), [Some(0), None, Some(0), Some(530)]);
    assert!(bit.steps().eq([(0, Step::Pull), (9, Step::LetGo), (18, Step::Look)]));
    for slot in [one, bit, reset] {
        let end = slot.steps().last().map(|(at, _)| at);
        assert!(end.zip(slot.alone()).is_some_and(|(end, start)| end - start <= Slot::ALONE));
    }
}
