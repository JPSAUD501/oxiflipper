// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_header::{Hearing, Moment, Said, Spy};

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
