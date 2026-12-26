// SPDX-License-Identifier: GPL-3.0-only

use std::collections::BTreeSet;

use oxiflipper_combo_cracker::lock::{Dial, HALVES, Lock, NUMBERS};
use oxiflipper_design::Line;

fn numbers<C: FromIterator<u8>>(text: &str) -> C {
    text.split_whitespace().map(|number| number.parse().expect("a number")).collect()
}

#[test]
fn the_dials_are_those_of_momentum() {
    let golden = oxiflipper_golden::open("apps/combinations");
    let labels = &golden.cases()[0];
    let all = |count, label: &dyn Fn(u8) -> Line| {
        (0..count).map(|at| label(at).as_str().to_owned()).collect::<Vec<_>>().join(" ")
    };
    assert_eq!(all(NUMBERS, &|at| Dial::Numbers.number(at)), labels.get("numbers"));
    assert_eq!(all(HALVES, &|at| Dial::Numbers.half(at)), labels.get("halves"));
    assert_eq!(all(NUMBERS, &|at| Dial::Letters.number(at)), labels.get("letters"));
    assert_eq!(all(HALVES, &|at| Dial::Letters.half(at)), labels.get("quarters"));
}

#[test]
fn every_lock_has_the_codes_of_momentum_but_for_the_two_that_cannot_be() {
    let golden = oxiflipper_golden::open("apps/combinations");
    let mut locks = 0;
    for (case, resistance) in golden.cases()[1..].iter().zip(0..HALVES) {
        let seconds: BTreeSet<u8> = numbers(case.get("seconds"));
        for line in case.all("thirds") {
            let (grooves, thirds) = line.split_once(',').expect("a comma");
            let grooves: Vec<u8> = numbers(grooves);
            let lock = Lock { grooves: [grooves[0], grooves[1]], resistance };
            // Theirs has the same number twice when both grooves lead to it.
            let theirs: BTreeSet<u8> = numbers(thirds);
            let ours: Vec<u8> = lock.thirds().collect();
            assert_eq!((ours.iter().copied().collect(), ours.len()), (theirs.clone(), theirs.len()), "{lock:?}");
            for third in ours {
                // Theirs says that two of the ten cannot be, and leaves it to the person to know which.
                let left = seconds.iter().filter(|second| ![2, 38].contains(&(**second + 40 - third).rem_euclid(40)));
                let codes = left.map(|second| [case.get("first").parse().expect("a number"), *second, third]);
                assert!(lock.codes(Some(third)).eq(codes), "{lock:?}");
                assert_eq!(lock.codes(Some(third)).count(), 8);
            }
            locks += 1;
        }
    }
    assert_eq!(locks, 1600);
}
