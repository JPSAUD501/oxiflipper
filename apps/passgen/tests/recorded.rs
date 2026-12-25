// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_passgen::Kind;

/// Momentum throws away one byte too many of each kind, so its last letter comes up less often than the others. Every
/// byte that it keeps gives the same letter here.
#[test]
fn each_byte_gives_the_letter_of_momentum_and_no_letter_comes_up_more_often() {
    let golden = oxiflipper_golden::open("apps/passwords");
    assert_eq!(golden.cases().len(), Kind::ALL.len());
    for (case, kind) in golden.cases().iter().zip(Kind::ALL) {
        assert_eq!(case.name(), kind.name());
        let theirs = case.quoted("letters");
        let mut times = [0; 256];
        for (byte, their) in (0..=u8::MAX).zip(theirs) {
            let our = kind.letter(byte);
            assert!(their == b' ' || our == Some(their), "{}: {byte}", case.name());
            our.into_iter().for_each(|letter| times[usize::from(letter)] += 1);
        }
        let mut times: Vec<i32> = times.into_iter().filter(|times| *times > 0).collect();
        times.dedup();
        assert_eq!(times.len(), 1, "{}", case.name());
    }
}
