// SPDX-License-Identifier: GPL-3.0-only

//! The bytes are written from the tables of the specification of the class, version 1.1.

use oxiflipper_ccid::{ABORT, ANSWER, COMMAND, Does, PACKET, Slot, asked};
use proptest::prelude::*;

const SAYS: &[u8] = &[0x3B, 0x00];

fn message(kind: u8, slot: u8, number: u8, rest: [u8; 3], data: &[u8]) -> Vec<u8> {
    let mut all = vec![kind];
    all.extend((data.len() as u32).to_le_bytes());
    all.extend([slot, number]);
    all.extend(rest);
    all.extend(data);
    all
}

/// Sends a message as a computer does, with an empty packet after a last one that is full.
fn say(slot: &mut Slot, message: &[u8]) -> Vec<Does> {
    let end = message.len().is_multiple_of(PACKET).then_some(&[][..]);
    let mut done: Vec<_> = message.chunks(PACKET).chain(end).map(|packet| slot.hear(packet)).collect();
    done.retain(|does| *does != Does::Nothing);
    done
}

/// What a message is answered with, that needs no card.
fn ask(slot: &mut Slot, kind: u8, number: u8, rest: [u8; 3], data: &[u8]) -> Vec<u8> {
    assert_eq!(say(slot, &message(kind, 0, number, rest, data)), [Does::Reply]);
    slot.reply().to_vec()
}

fn with_power() -> Slot {
    let mut slot = Slot::new();
    slot.insert(SAYS);
    assert_eq!(ask(&mut slot, 0x62, 0, [0; 3], &[]), [0x80, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0x3B, 0x00]);
    slot
}

#[test]
fn the_state_of_the_card_follows_its_power() {
    let mut slot = Slot::new();
    let status = |slot: &mut Slot| ask(slot, 0x65, 7, [0; 3], &[]);
    assert_eq!(status(&mut slot), [0x81, 0, 0, 0, 0, 0, 7, 2, 0, 1]);
    // It cannot be turned on, or asked anything.
    assert_eq!(ask(&mut slot, 0x62, 8, [0; 3], &[]), [0x80, 0, 0, 0, 0, 0, 8, 0x42, 0xFE, 0]);
    assert_eq!(ask(&mut slot, 0x6F, 9, [0; 3], &[1, 2, 0, 0]), [0x80, 0, 0, 0, 0, 0, 9, 0x42, 0xFE, 0]);
    slot.insert(SAYS);
    assert_eq!(status(&mut slot), [0x81, 0, 0, 0, 0, 0, 7, 1, 0, 1]);
    assert_eq!(ask(&mut slot, 0x6F, 9, [0; 3], &[1, 2, 0, 0]), [0x80, 0, 0, 0, 0, 0, 9, 0x41, 0xFE, 0]);
    // 3 V is not there, and 5 V is.
    assert_eq!(ask(&mut slot, 0x62, 1, [2, 0, 0], &[]), [0x80, 0, 0, 0, 0, 0, 1, 0x41, 7, 0]);
    assert_eq!(ask(&mut slot, 0x62, 2, [1, 0, 0], &[]), [0x80, 2, 0, 0, 0, 0, 2, 0, 0, 0, 0x3B, 0x00]);
    assert_eq!(status(&mut slot), [0x81, 0, 0, 0, 0, 0, 7, 0, 0, 0]);
    assert_eq!(ask(&mut slot, 0x63, 3, [0; 3], &[]), [0x81, 0, 0, 0, 0, 0, 3, 1, 0, 1]);
    slot.remove();
    assert_eq!(status(&mut slot), [0x81, 0, 0, 0, 0, 0, 7, 2, 0, 1]);
}

#[test]
fn a_command_goes_to_the_card_and_its_answer_comes_back() {
    let mut slot = with_power();
    let mut into = [0; COMMAND];
    for length in [1, 5, PACKET - 10, PACKET, 2 * PACKET - 10, COMMAND] {
        let command: Vec<u8> = (0..length).map(|byte| byte as u8).collect();
        assert_eq!(say(&mut slot, &message(0x6F, 0, 4, [0; 3], &command)), [Does::Command]);
        assert_eq!(slot.take(&mut into), Some(length));
        assert_eq!((&into[..length], slot.take(&mut [0; COMMAND])), (&command[..], None));
        assert_eq!(slot.answer(&[7; ANSWER]), Does::Reply);
        assert_eq!(slot.reply()[..10], [0x80, 2, 1, 0, 0, 0, 4, 0, 0, 0]);
        assert_eq!(slot.reply()[10..], [7; ANSWER]);
    }
}

/// Momentum's reader writes it after the end of its buffer.
#[test]
fn a_message_longer_than_there_is_room_for_does_not_disturb_the_next() {
    let mut slot = with_power();
    let mut into = [0; COMMAND];
    assert_eq!(say(&mut slot, &message(0x6F, 0, 4, [0; 3], &[9; 3000])), [Does::Command]);
    assert_eq!((slot.take(&mut into), into), (Some(3000), [9; COMMAND]));
    slot.answer(&[0x6F, 0]);
    // It says that more comes than does.
    let mut short = message(0x6F, 0, 5, [0; 3], &[1; 20]);
    short[1] = 200;
    assert_eq!(say(&mut slot, &short), [Does::Reply]);
    assert_eq!(slot.reply(), [0x80, 0, 0, 0, 0, 0, 5, 0x40, 1, 0]);
    // Not even a header.
    assert_eq!(say(&mut slot, &[0x65, 0, 0]), []);
    assert_eq!(ask(&mut slot, 0x65, 6, [0; 3], &[]), [0x81, 0, 0, 0, 0, 0, 6, 0, 0, 0]);
}

#[test]
fn the_parameters_are_those_that_the_computer_set() {
    let mut slot = with_power();
    let first = [0x82, 5, 0, 0, 0, 0, 1, 0, 0, 0, 0x11, 0, 0, 10, 0];
    assert_eq!(ask(&mut slot, 0x6C, 1, [0; 3], &[]), first);
    let t1 = [0x82, 7, 0, 0, 0, 0, 1, 0, 0, 1, 0x18, 0x10, 0, 0x45, 0, 0xFE, 0];
    assert_eq!(ask(&mut slot, 0x61, 1, [1, 0, 0], &t1[10..]), t1);
    assert_eq!(ask(&mut slot, 0x6C, 1, [0; 3], &[]), t1);
    // Too short for T=1, and a protocol that there is not.
    assert_eq!(ask(&mut slot, 0x61, 1, [1, 0, 0], &[0; 5]), [0x82, 0, 0, 0, 0, 0, 1, 0x40, 1, 0]);
    assert_eq!(ask(&mut slot, 0x61, 1, [2, 0, 0], &[0; 5]), [0x82, 0, 0, 0, 0, 0, 1, 0x40, 7, 0]);
    assert_eq!(ask(&mut slot, 0x6D, 1, [0; 3], &[]), first);
}

#[test]
fn what_it_cannot_do_is_answered_with_a_failure_of_the_right_kind() {
    let mut slot = with_power();
    let kinds = [(0x6B, 0x83), (0x6E, 0x81), (0x6A, 0x81), (0x69, 0x80), (0x71, 0x81), (0x73, 0x84), (0x05, 0x81)];
    for (kind, answered) in kinds {
        assert_eq!(ask(&mut slot, kind, 3, [0; 3], &[0; 8]), [answered, 0, 0, 0, 0, 0, 3, 0x40, 0, 0], "{kind:02X}");
    }
    assert_eq!(say(&mut slot, &message(0x65, 1, 3, [0; 3], &[])), [Does::Reply]);
    assert_eq!(slot.reply()[..9], [0x81, 0, 0, 0, 0, 1, 3, 0x42, 5]);
}

#[test]
fn a_command_that_is_given_up_gets_no_answer() {
    let mut slot = with_power();
    let command = message(0x6F, 0, 4, [0; 3], &[1, 2, 0, 0]);
    let status = [0x81, 0, 0, 0, 0, 0, 5, 0, 0, 0];
    for is_control_first in [true, false] {
        assert_eq!(say(&mut slot, &command), [Does::Command]);
        assert_eq!(slot.take(&mut [0; COMMAND]), Some(4));
        // While the card thinks, only its state can be asked for.
        assert_eq!(ask(&mut slot, 0x6F, 9, [0; 3], &[1; 4])[7..9], [0x40, 0xE0]);
        assert_eq!(ask(&mut slot, 0x65, 5, [0; 3], &[]), status);
        let in_message = |slot: &mut Slot| say(slot, &message(0x72, 0, 5, [0; 3], &[])).pop().unwrap_or(Does::Nothing);
        let on_control = |slot: &mut Slot| slot.abort(0x0500);
        let steps: [&dyn Fn(&mut Slot) -> Does; 2] =
            if is_control_first { [&on_control, &in_message] } else { [&in_message, &on_control] };
        assert_eq!(steps[0](&mut slot), Does::Nothing);
        assert_eq!(ask(&mut slot, 0x65, 9, [0; 3], &[])[7..9], [0x40, 0xFF]);
        assert_eq!(steps[1](&mut slot), Does::Reply);
        assert_eq!(slot.reply(), status);
        assert_eq!(slot.answer(&[0x90, 0]), Does::Nothing);
    }
    assert_eq!((asked(ABORT), asked(2)), (None, Some(16_000_u32.to_le_bytes())));
}

proptest! {
    /// Whatever a computer sends, the reader still answers after it.
    #[test]
    fn nothing_that_is_sent_stops_it(packets in proptest::collection::vec(proptest::collection::vec(any::<u8>(), 0..=PACKET), 0..40)) {
        let mut slot = with_power();
        for packet in &packets {
            if slot.hear(packet) == Does::Command {
                prop_assert!(slot.take(&mut [0; COMMAND]).is_some());
                prop_assert_eq!(slot.answer(&[0x90, 0]), Does::Reply);
            }
        }
        slot.restart();
        prop_assert_eq!(ask(&mut slot, 0x65, 9, [0; 3], &[]), [0x81, 0, 0, 0, 0, 0, 9, 1, 0, 1]);
    }
}
