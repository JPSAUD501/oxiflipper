// SPDX-License-Identifier: GPL-3.0-only

//! What happens around the protocols while the radio listens. The numbers are those of Momentum's app, which cannot be
//! asked for these, so they were read in it.

use oxiflipper_signal::{Decoder, Pulse};
use oxiflipper_subghz::{
    Added, Code, Debounce, Extra, Gate, Group, Hidden, History, Hopper, Pace, Protocol, Receiver, Selection, Strength,
    WhenFull,
};

const QUIET: Strength = Strength(-950);
const LOUD: Strength = Strength(-600);

fn code(key: u64, pulse: u32) -> Code {
    let code = Code::new(Protocol::Princeton, 24, key).expect("it has 24 bits");
    code.with(Extra::Pace(Pace { pulse, guard: Some(30) }))
}

#[test]
fn a_held_remote_is_one_line_in_the_history() {
    let mut history: History<u32, 3> = History::new(WhenFull::Stop);
    assert_eq!(history.add(code(1, 400), 0, 1000), Added::New);
    // It is measured a little faster now.
    assert_eq!(history.add(code(1, 390), 0, 1599), Added::Held);
    assert_eq!(history.add(code(1, 400), 0, 2100), Added::Held);
    assert_eq!(history.add(code(1, 400), 7, 2700), Added::New);
    // Another remote is new however fast it comes, and so is the first one after it.
    assert_eq!(history.add(code(2, 400), 0, 2701), Added::New);
    assert_eq!(history.add(code(1, 400), 0, 2702), Added::Full);
    let items: Vec<_> = history.items().map(|item| (item.code.key(), item.with, item.times_before)).collect();
    assert_eq!(items, [(1, 0, 0), (1, 7, 1), (2, 0, 0)]);

    history.remove_repeats();
    let items: Vec<_> = history.items().map(|item| (item.code.key(), item.with, item.times_before)).collect();
    assert_eq!(items, [(1, 7, 1), (2, 0, 0)]);
}

#[test]
fn a_full_history_can_forget_the_oldest() {
    let mut history: History<(), 2> = History::new(WhenFull::ForgetOldest);
    for key in 1..=3 {
        assert_eq!(history.add(code(key, 400), (), 0), Added::New);
    }
    assert_eq!(history.items().map(|item| item.code.key()).collect::<Vec<_>>(), [2, 3]);
}

/// The clock of the device starts again after 49 days.
#[test]
fn a_held_remote_is_still_held_when_the_clock_starts_again() {
    let mut history: History<(), 2> = History::new(WhenFull::Stop);
    history.add(code(1, 400), (), u32::MAX - 100);
    assert_eq!(history.add(code(1, 400), (), 100), Added::Held);
}

#[test]
fn a_recording_stops_one_second_after_the_signal() {
    let mut gate = Gate::new(Some(Strength(-700)));
    assert!(!gate.is_open(QUIET));
    assert!(gate.is_open(LOUD));
    assert_eq!((0..12).filter(|_| gate.is_open(QUIET)).count(), 9);
    assert!(gate.is_open(Strength(-700)));
    assert!(Gate::new(None).is_open(QUIET));
}

#[test]
fn hopping_stays_for_a_second_where_something_is_heard() {
    let mut hopper = Hopper::new(3, Strength(-900));
    assert_eq!([QUIET; 4].map(|strength| hopper.next(strength)), [Some(1), Some(2), Some(0), Some(1)]);
    assert_eq!(hopper.next(LOUD), None);
    let stays = (0..30).take_while(|_| hopper.next(QUIET).is_none()).count();
    assert_eq!(stays, 10);
    assert_eq!(hopper.next(QUIET), Some(0));
}

#[test]
fn a_short_cut_in_a_pulse_is_not_there() {
    let mut debounce = Debounce::default();
    let heard = [Pulse::high(200), Pulse::low(29), Pulse::high(171), Pulse::low(400), Pulse::high(30)];
    let mut pulses: Vec<Pulse> = heard.into_iter().filter_map(|pulse| debounce.feed(pulse)).collect();
    pulses.extend(debounce.silence());
    assert_eq!(pulses, [Pulse::high(400), Pulse::low(400), Pulse::high(30)]);
}

fn princeton() -> Vec<Pulse> {
    let golden = oxiflipper_golden::open("subghz/encode");
    let case = golden.cases().iter().find(|case| case.name() == "princeton").expect("it is recorded");
    case.pulses("round").repeat(4).into_iter().map(crate::support::pulse).collect()
}

fn hear(receiver: &mut Receiver, pulses: &[Pulse]) -> usize {
    pulses.iter().filter_map(|pulse| receiver.feed(*pulse)).count()
}

#[test]
fn a_protocol_that_a_person_hid_is_not_heard() {
    let mut receiver = Receiver::new(Hidden::default().set(Group::Princeton, true).selection());
    assert_eq!(hear(&mut receiver, &princeton()), 0);
    receiver.select(Selection::ALL);
    assert_eq!(hear(&mut receiver, &princeton()), 1);
}

/// The silence after a code is part of it, and nobody knows how long it gets while it lasts.
#[test]
fn the_last_code_is_heard_without_another_signal_after_it() {
    let mut receiver = Receiver::new(Selection::ALL);
    let pulses = princeton();
    let one = pulses.len() / 4;
    assert_eq!(hear(&mut receiver, &pulses[one - 1..3 * one - 1]), 0);
    assert_eq!(receiver.silence().map(|code| code.key()), Some(0x95_D5D4));
    assert_eq!(receiver.silence(), None);
}
