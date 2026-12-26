// SPDX-License-Identifier: GPL-3.0-only

//! What a band's limit makes of the levels of a preset. The levels here are those that the data sheet recommends (tables
//! 37 and 39), and not the ones of the driver's own table, which comes from another document of TI.

use oxiflipper_cc1101::{Airtime, Band, Direct, Frequency, Place, Preset, Range, Refusal, Rules, Trouble};

use crate::pretend::Bench;

fn at(hertz: u32) -> Frequency {
    Frequency::new(hertz).expect("the chip has it")
}

/// The levels that the chip has when it sends in a band with this limit.
fn sent_with(place: &str, preset: &Preset<Direct>, hertz: u32, dbm: i8) -> Result<[u8; 8], Trouble> {
    let bands = [Band { from: 300_000_000, to: 928_000_000, power: dbm, duty: 100 }];
    let rules = Rules { range: Range::Usual, place: Place::Bands(&bands) };
    let (bench, airtime) = (Bench::new(None), Airtime::new(|| 0));
    let tuned = bench.radio(place).tune(preset, at(hertz)).expect("it tunes");
    let _sending = tuned.send(&rules, &airtime).map_err(|failed| failed.trouble)?;
    let power = bench.chip().power;
    Ok(power)
}

/// OOK from a file, silent for a 0 and with this level for a 1.
fn ook(level: u8) -> Preset<Direct> {
    Preset::<Direct>::read(&[0x08, 0x32, 0x22, 0x11, 0, 0, 0, level, 0, 0, 0, 0, 0, 0]).expect("it can be used")
}

const fn only(level: u8) -> [u8; 8] {
    [0, level, 0, 0, 0, 0, 0, 0]
}

#[test]
fn a_level_stays_when_the_band_allows_it_and_is_lowered_when_not() {
    for (hertz, levels) in [
        (315_000_000, [(0x34, -10), (0x51, 0), (0x85, 5), (0xCB, 7), (0xC2, 10)]),
        (433_920_000, [(0x34, -10), (0x60, 0), (0x84, 5), (0xC8, 7), (0xC0, 10)]),
        (868_350_000, [(0x26, -10), (0x50, 0), (0x86, 5), (0xCD, 7), (0xC5, 10)]),
        (915_000_000, [(0x27, -10), (0x8E, 0), (0x84, 5), (0xCC, 7), (0xC3, 10)]),
    ] {
        for (level, dbm) in levels {
            let sent = |level, limit| sent_with("inside", &ook(level), hertz, limit).expect("it sends");
            // The driver can be off to the safe side, because it does not know which inductors there are.
            assert_eq!(sent(level, dbm + 2), only(level), "{level:#x} at {hertz} Hz");
            let [silence, lowered, ..] = sent(level, dbm - 1);
            assert_eq!(silence, 0, "a 0 stays silent");
            assert_ne!(lowered, level, "{level:#x} at {hertz} Hz");
            assert_eq!(sent(lowered, dbm - 1), only(lowered), "what it got fits in that band");
        }
    }
}

#[test]
fn every_band_of_ours_lets_the_chip_give_its_most() {
    // Also with a level that TI does not list, which upstream sends on as it is.
    for level in [0xC0, 0xFF] {
        for hertz in [315_000_000, 433_920_000, 868_350_000, 915_000_000] {
            assert_eq!(sent_with("module", &ook(level), hertz, 12), Ok(only(level)));
        }
    }
    assert_ne!(sent_with("inside", &ook(0xFF), 433_920_000, 11), Ok(only(0xFF)));
}

/// It adds 11 dB to the chip.
#[test]
fn an_amplifier_counts() {
    let sent = |level| sent_with("amplifier", &ook(level), 433_920_000, 12);
    assert_eq!(sent(0x60), Ok(only(0x60)), "0 dBm");
    for too_much in [0x84, 0xC8, 0xC0] {
        assert_ne!(sent(too_much), Ok(only(too_much)));
    }
}

#[test]
fn a_band_for_less_than_the_chip_can_do_is_no_band() {
    let refused = Err(Trouble::Refused(Refusal::OutsideBands));
    assert_eq!(sent_with("inside", &Preset::AM650, 433_920_000, -64), refused);
}

#[test]
fn each_signal_has_the_power_of_its_own_band() {
    let bands = [
        Band { from: 433_050_000, to: 434_790_000, power: 0, duty: 100 },
        Band { from: 868_000_000, to: 868_600_000, power: 14, duty: 100 },
    ];
    let limited = Rules { range: Range::Usual, place: Place::Bands(&bands) };
    let ignored = Rules { place: Place::Ignored, ..limited };
    let (bench, airtime) = (Bench::new(None), Airtime::new(|| 0));
    let mut tuned = bench.radio("inside").tune(&Preset::FM476, at(433_920_000)).expect("it tunes");
    for (hertz, rules, is_full) in [
        (433_920_000, limited, false),
        (868_350_000, limited, true),
        (433_920_000, limited, false),
        (433_920_000, ignored, true),
    ] {
        let sending = tuned.retune(at(hertz)).expect("it tunes").send(&rules, &airtime).expect("it sends");
        assert_eq!(bench.chip().power[0] == 0xC0, is_full, "{hertz} Hz");
        tuned = sending.stop().expect("it stops");
    }
}
