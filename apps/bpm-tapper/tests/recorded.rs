// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_bpm_tapper::tempo::{Bpm, Tempo};

/// "120.00" in hundredths.
fn hundredths(text: &str) -> i64 {
    text.replace('.', "").parse().expect("a number with two decimals")
}

#[test]
fn the_same_taps_give_the_same_tempo() {
    for case in oxiflipper_golden::open("apps/bpm_tapper").cases() {
        let mut tempo = Tempo::default();
        // The clock goes round on the way.
        let mut now = u32::MAX - 1_000;
        tempo.tap(now);
        for line in case.all("tap") {
            let [taps, gaps, gap, bpm, double, half] =
                line.split(' ').collect::<Vec<_>>().try_into().expect("six numbers");
            now = now.wrapping_add(gap.parse().expect("milliseconds"));
            tempo.tap(now);
            assert_eq!(tempo.taps().to_string(), taps, "{}", case.name());
            assert_eq!(tempo.gaps().to_string(), gaps, "{}", case.name());
            assert_eq!(tempo.gap().map(|gap| gap.to_string()).as_deref(), Some(gap), "{}", case.name());
            for (ours, theirs) in [(tempo.bpm(), bpm), (tempo.double(), double), (tempo.half(), half)] {
                let Bpm(ours) = ours.expect("two taps are enough");
                // Theirs goes through numbers of 32 bits, which have no more than seven digits.
                let off = i64::from(ours) - hundredths(theirs);
                assert!(off.abs() <= 1, "{}: {ours} and {theirs}", case.name());
            }
        }
    }
}

#[test]
fn after_a_rest_the_next_song_has_nothing_of_the_last_one() {
    let mut tempo = Tempo::default();
    [0, 1_000, 2_000, 60_000, 60_500].into_iter().for_each(|now| tempo.tap(now));
    assert_eq!((tempo.taps(), tempo.bpm()), (2, Some(Bpm(12_000))));
}
