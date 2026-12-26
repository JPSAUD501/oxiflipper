// SPDX-License-Identifier: GPL-3.0-only

//! What a pin did, as whoever reads it later hears it.

use oxiflipper_header::{Moment, Stays, Trace};
use proptest::prelude::*;

const fn at(microseconds: u32) -> Moment {
    Moment { ticks: microseconds as u64 * 32_768 / 1_000_000, beats: microseconds * 64 }
}

/// Listens to a pin that is low, and hears these edges: when, and how it was right after.
fn hear<const ROOM: usize>(edges: &[(u32, bool)]) -> (Trace, Stays<ROOM>) {
    let (mut heard, mut stays) = (Trace::new(false, at(0)), Stays::new(false));
    for &(time, is_high) in edges {
        heard.edge(is_high, at(time), |is_high, stay| stays.add(is_high, stay));
    }
    (heard, stays)
}

#[test]
fn a_pulse_that_was_over_before_the_look_still_counts() {
    let (heard, mut stays) = hear::<8>(&[(100, true), (150, false), (400, false), (500, true)]);
    let mut all = [0; 8];
    assert_eq!((stays.take(&mut all), all), (5, [100, 50, 250, 0, 100, 0, 0, 0]));
    assert_eq!(heard.changes(), 5);
}

#[test]
fn a_line_that_was_closed_makes_no_time_up() {
    let mut heard = Trace::new(false, at(0));
    heard.look(true);
    let mut ended = Vec::new();
    heard.edge(false, at(900), |is_high, stay| ended.push((is_high, stay)));
    heard.edge(true, at(1_000), |is_high, stay| ended.push((is_high, stay)));
    assert_eq!((heard.changes(), ended), (3, vec![(false, 100)]));
}

proptest! {
    /// Whatever is lost, the ones that are told are whole, in their order, and their levels take turns.
    #[test]
    fn a_reader_that_comes_late(waits in prop::collection::vec((1..5_000_u32, any::<bool>()), 1..80), reads in 1..5_usize) {
        let (mut heard, mut stays) = (Trace::new(false, at(0)), Stays::<4>::new(false));
        let (mut time, mut is_high, mut told) = (0, false, Vec::new());
        for &(wait, is_read) in &waits {
            time += wait;
            is_high = !is_high;
            heard.edge(is_high, at(time), |is_high, stay| stays.add(is_high, stay));
            if is_read {
                let mut into = vec![0; reads];
                let count = stays.take(&mut into);
                told.extend(into.into_iter().take(count));
            }
        }
        prop_assert_eq!(heard.changes() as usize, waits.len());
        // The nth one that is told has the level of the nth, and comes after the ones before it.
        let mut from = 0;
        for (place, stay) in told.iter().enumerate() {
            let found = (from..waits.len()).find(|&other| other % 2 == place % 2 && waits[other].0 == *stay);
            prop_assert!(found.is_some(), "{stay} was never heard there");
            from = found.unwrap_or_default() + 1;
        }
    }
}
