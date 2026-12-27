// SPDX-License-Identifier: GPL-3.0-only

//! What happens around the protocols while the radio listens. The numbers are those of Momentum's app, which cannot be
//! asked for these, so they were read in it.

use oxiflipper_signal::Pulse;
use oxiflipper_subghz::{Codes, Debounce, Gate, Group, Hidden, Hopper, Selection, Strength};

use crate::support::codes;

const QUIET: Strength = Strength(-950);
const LOUD: Strength = Strength(-600);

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

fn hear(codes: &mut dyn Codes, pulses: &[Pulse]) -> usize {
    pulses.iter().filter_map(|pulse| codes.hear(*pulse)).count()
}

#[test]
fn a_protocol_that_a_person_hid_is_not_heard() {
    let mut codes = codes();
    codes.listen(Hidden::default().set(Group::Princeton, true).selection());
    assert_eq!(hear(&mut *codes, &princeton()), 0);
    codes.listen(Selection::ALL);
    assert_eq!(hear(&mut *codes, &princeton()), 1);
}

/// The silence after a code is part of it, and nobody knows how long it gets while it lasts.
#[test]
fn the_last_code_is_heard_without_another_signal_after_it() {
    let mut codes = codes();
    codes.listen(Selection::ALL);
    let pulses = princeton();
    let one = pulses.len() / 4;
    assert_eq!(hear(&mut *codes, &pulses[one - 1..3 * one - 1]), 0);
    assert_eq!(codes.silence().map(|code| code.key()), Some(0x95_D5D4));
    assert_eq!(codes.silence(), None);
}
