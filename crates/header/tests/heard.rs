// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_header::{Hearing, Moment, Said, Spy, Walk};

fn at(micros: u32) -> Moment {
    Moment { ticks: u64::from(micros) * 32_768 / 1_000_000, beats: micros * 64 }
}

#[test]
fn a_silence_is_told_once_and_after_each_signal() {
    let mut pulses = Vec::new();
    let mut hearing = Hearing::new(true, at(0), 500);
    assert_eq!(hearing.silent_in(at(100)), Some(400));
    hearing.edge(false, at(400), |is_high, length| pulses.push((is_high, length)));
    assert_eq!(hearing.silent_in(at(1_000)), Some(0));
    hearing.told();
    assert_eq!(hearing.silent_in(at(5_000)), None);
    hearing.edge(true, at(6_000), |is_high, length| pulses.push((is_high, length)));
    assert_eq!(hearing.silent_in(at(6_100)), Some(400));
    assert_eq!(pulses, [(true, 400), (false, 5_600)]);
}

/// Bit by bit as a device says it, where the next one begins without a stop.
#[test]
fn what_others_say_is_heard() {
    let mut spy = Spy::new();
    let byte = |spy: &mut Spy, byte: u8, is_taken: bool| -> Vec<Said> {
        let bits = (0..8).map(|bit| byte << bit & 0x80 != 0).chain([!is_taken]);
        bits.filter_map(|bit| spy.clock(bit)).collect()
    };
    assert_eq!(byte(&mut spy, 0x55, true), [], "nobody had begun");
    assert_eq!(spy.data(false), Some(Said::Start));
    assert_eq!(byte(&mut spy, 0x90, true), [Said::Byte { byte: 0x90, is_taken: true }]);
    spy.clock(true);
    assert_eq!(spy.data(false), Some(Said::Start));
    assert_eq!(byte(&mut spy, 0x91, true), [Said::Byte { byte: 0x91, is_taken: true }]);
    assert_eq!(byte(&mut spy, 0xff, false), [Said::Byte { byte: 0xff, is_taken: false }]);
    spy.clock(false);
    assert_eq!(spy.data(true), Some(Said::Stop));
    assert_eq!(spy.data(true), None);
}

#[test]
fn every_chip_on_the_wire_is_found_once() {
    let mut chips = [0x01a1_b2c3_d4e5_f68f_u64, 0x01a1_b2c3_d4e5_f68e, 0, u64::MAX, 0x2800_0000_0000_0001, 0x28];
    let walk = |mut walk: Walk| {
        let mut left = chips.to_vec();
        for bit in 0..Walk::BITS {
            let is = |chip: &u64, value| chip >> bit & 1 == value;
            let one = walk.step(left.iter().any(|chip| is(chip, 0)), left.iter().any(|chip| is(chip, 1)))?;
            left.retain(|chip| is(chip, one.into()));
        }
        Some(walk)
    };
    let mut found = Vec::new();
    let mut next = walk(Walk::to_the_first());
    while let Some(walked) = next {
        found.push(u64::from_le_bytes(walked.found()));
        assert!(found.len() <= chips.len(), "it goes round");
        next = walk(Walk::along(walked.found())).and_then(|known| known.to_the_next()).and_then(walk);
    }
    found.sort_unstable();
    chips.sort_unstable();
    assert_eq!(found, chips);

    // From application note 27 of the maker.
    let number = u64::from_le_bytes([0x02, 0x1c, 0xb8, 0x01, 0, 0, 0, 0xa2]);
    assert!(walk_along(number).is_whole());
    assert!(!walk_along(number ^ 1 << 20).is_whole());
}

fn walk_along(chip: u64) -> Walk {
    let mut walk = Walk::to_the_first();
    for bit in 0..Walk::BITS {
        walk.step(chip >> bit & 1 == 0, chip >> bit & 1 == 1);
    }
    walk
}
