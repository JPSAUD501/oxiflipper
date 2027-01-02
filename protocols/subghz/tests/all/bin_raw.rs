// SPDX-License-Identifier: GPL-3.0-only

//! Signals that no protocol knows, against what Momentum finds in them.

use oxiflipper_signal::{Encoder, Pulse};
use oxiflipper_subghz::{BinRaw, BinRawFinder, Position, Preset, Radio, ShortPulse, Strength};
use proptest::prelude::*;

use crate::support::{joined, pulse, text, write};

const QUIET: Strength = Strength(-950);
const LOUD: Strength = Strength(-600);

fn find(pulses: impl IntoIterator<Item = Pulse>) -> Option<BinRaw> {
    let mut room = [ShortPulse::NONE; 2048];
    let mut finder = BinRawFinder::NEW;
    let mut found = BinRaw::EMPTY;
    for strength in [QUIET, QUIET, LOUD] {
        assert!(!finder.hear(&room, strength, &mut found));
    }
    pulses.into_iter().for_each(|pulse| finder.feed(&mut room, pulse));
    assert!(!finder.hear(&room, LOUD, &mut found));
    finder.hear(&room, QUIET, &mut found).then_some(found)
}

fn file(bin_raw: &BinRaw) -> String {
    let radio = Radio { frequency: 433_920_000, preset: Preset::Am650, position: None::<Position> };
    write(radio.lines()) + &write(bin_raw.lines())
}

#[test]
fn the_bits_of_a_signal_are_those_that_upstream_finds() {
    for case in oxiflipper_golden::open("subghz-engine/bin_raw").cases() {
        let found = find(case.pulses("pulses").into_iter().map(pulse));
        let ours = found.as_ref().map(file);
        let expected = case.find("file").map(|_| text(case, "file"));
        match case.name() {
            // Upstream counts a bit for each pulse that is too short to be one, and then sends it as silence.
            "came_atomo_raw" => {
                assert_eq!(ours, expected.map(|file| file.replace("757", "755").replace("253", "251")));
                continue;
            }
            // Upstream keeps the size that it saw last of those that repeat, and not the most frequent.
            "kia_seed_raw" => {
                assert_eq!(ours.map(|file| file.matches("Bit_RAW").count()), Some(5));
                continue;
            }
            // Noise. Upstream takes two blocks for the same although one is longer, or when all but the last byte is
            // silence.
            "clemsa_raw" | "holtek_raw" | "honeywell_wdb_raw" | "security_pls_1_0_raw" => {
                assert_eq!(ours, None, "{}", case.name());
                continue;
            }
            name => assert_eq!(ours, expected, "{name}"),
        }
        if let Some(found) = found {
            let mut player = found.play();
            let once: Vec<Pulse> = player.by_ref().collect();
            let sent: Vec<Pulse> = case.pulses("sent").into_iter().map(pulse).collect();
            // When a round ends with the signal there and starts with it too, that is one pulse.
            assert!(joined(once.repeat(2)).starts_with(&sent) && once.len() - sent.len() <= 1, "{}", case.name());
            player.again();
            assert_eq!(player.collect::<Vec<_>>(), once);
        }
    }
}

/// Upstream takes the shorter one for the pulse, or finds nothing, depending on which of the two comes more often.
#[test]
fn a_pulse_can_be_shorter_than_all_that_is_heard() {
    let code = [true, false, false, true, true, true, false, true, false, false, true, false].repeat(2);
    let bits = code.iter().flat_map(|bit| if *bit { [600, -400] } else { [400, -600] });
    let round: Vec<Pulse> = [400, -6000].into_iter().chain(bits).map(pulse).collect();
    let found = find(round.repeat(8)).expect("it is a signal");
    assert_eq!(found.pulse(), 200);
    let sent: Vec<Pulse> = found.play().collect();
    assert_eq!(joined(sent.repeat(2))[..round.len()], joined([&round[1..], &round[..1]].concat())[..]);
}

proptest! {
    #[test]
    fn no_signal_is_too_strange(lengths in prop::collection::vec(prop_oneof![
        any::<u32>(), 1_u32..3_000, prop::sample::select(&[200_u32, 400, 600, 1200, 12_000][..]),
    ], 0..2100)) {
        let pulses = lengths.into_iter().enumerate().map(|(at, length)| {
            if at.is_multiple_of(2) { Pulse::high(length) } else { Pulse::low(length) }
        });
        if let Some(found) = find(pulses) {
            prop_assert!(found.pulse() > 0);
            prop_assert!(found.play().count() > 0);
        }
    }
}
