// SPDX-License-Identifier: GPL-3.0-only

use super::tunings::{INSTRUMENTS, Notes};

#[test]
fn every_note_is_that_of_momentum() {
    let golden = oxiflipper_golden::open("apps/tuning_fork");
    let expected: Vec<_> =
        golden.cases().iter().flat_map(|case| case.all("note").map(|note| (case.name(), note))).collect();
    let tunings = INSTRUMENTS.iter().flat_map(|instrument| instrument.tunings);
    // Momentum has a tuning for each fork, and here they are one list.
    let pitches: Vec<u32> = tunings
        .clone()
        .flat_map(|tuning| (0..tuning.notes.count()).filter_map(|at| tuning.notes.pitch(at)))
        .map(|pitch| pitch.0)
        .collect();
    assert_eq!(pitches.len(), expected.len());
    for (pitch, (name, note)) in pitches.into_iter().zip(expected) {
        let hertz: f64 = note.parse().expect("it is a number");
        assert!((f64::from(pitch) / 100.0 - hertz).abs() < 0.011, "{name}: {pitch} is not {note}");
    }
    let strings: Vec<usize> =
        tunings.filter(|tuning| matches!(tuning.notes, Notes::Strings(_))).map(|tuning| tuning.notes.count()).collect();
    let cases = golden.cases().iter().map(|case| case.all("note").count());
    assert_eq!(strings, cases.take(strings.len()).collect::<Vec<_>>());
}
