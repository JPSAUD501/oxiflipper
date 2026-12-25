// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_ibutton::{Cyfral, Decoder, Encoder, Key, Metakom};
use oxiflipper_signal::{Decoder as _, Encoder as _, Level, Pulse};
use proptest::prelude::*;

/// Several rounds, as the wire has them.
fn play(mut encoder: Encoder, rounds: usize) -> Vec<Pulse> {
    let mut pulses: Vec<Pulse> = Vec::new();
    for _ in 0..rounds {
        for pulse in encoder.by_ref() {
            match pulses.last_mut() {
                Some(last) if last.level() == pulse.level() => {
                    *last = Pulse::new(last.level(), last.length() + pulse.length());
                }
                _ => pulses.push(pulse),
            }
        }
        encoder.again();
    }
    pulses
}

fn hear(pulses: &[Pulse]) -> Vec<Key> {
    let mut decoder = Decoder::new();
    pulses.iter().filter_map(|pulse| decoder.feed(*pulse)).collect()
}

/// One or two in three parts of a bit, or a whole one, as a letter.
fn letters(pulses: impl Iterator<Item = Pulse>) -> String {
    pulses
        .map(|pulse| match (pulse.level(), pulse.length()) {
            (Level::Low, 41) => 'l',
            (Level::Low, 83) => 'L',
            (Level::High, 41) => 'h',
            (Level::High, 83) => 'H',
            (Level::Low, 125) => '_',
            _ => '?',
        })
        .collect()
}

/// The words are written down from the tables in `protocol_cyfral.c`.
#[test]
fn a_cyfral_is_sent_with_the_pulses_of_upstream() {
    // 0xE4 has the pairs 3, 2, 1, 0, and 0x1B those the other way round. The high byte goes first.
    let bits = "0001".to_owned() + "1110110110110111" + "0111101111011110";
    let expected: String = bits.chars().map(|bit| if bit == '1' { "lH" } else { "Lh" }).collect();
    assert_eq!(letters(Cyfral([0x1B, 0xE4]).encoder()), expected);
}

/// The same from `protocol_metakom.c`.
#[test]
fn a_metakom_is_sent_with_the_pulses_of_upstream() {
    let bits = "010".to_owned() + "00000011" + "11111111" + "00000000" + "10000001";
    let expected: String = bits.chars().map(|bit| if bit == '1' { "Hl" } else { "hL" }).collect();
    assert_eq!(letters(Metakom([0x81, 0x00, 0xFF, 0x03]).encoder()), format!("_{expected}"));
}

#[test]
fn every_cyfral_is_heard_again() {
    for number in 0..=u16::MAX {
        let key = Cyfral(number.to_le_bytes());
        assert_eq!(hear(&play(key.encoder(), 2)), [Key::Cyfral(key)]);
    }
}

fn metakom() -> impl Strategy<Value = Metakom> {
    any::<[u8; 4]>().prop_map(|bytes| Metakom(bytes.map(|byte| byte ^ (byte.count_ones() % 2) as u8)))
}

proptest! {
    #[test]
    fn a_metakom_is_heard_wherever_the_listening_starts(key in metakom(), skip in 0usize..70) {
        let heard = hear(&play(key.encoder(), 5)[skip..]);
        prop_assert!(heard.len() >= 2, "{heard:?}");
        prop_assert!(heard.iter().all(|heard| *heard == Key::Metakom(key)), "{heard:?}");
    }

    /// The clock of a key is not exact, and neither is the comparator.
    #[test]
    fn a_key_with_another_clock_is_heard(
        metakom in metakom(),
        cyfral: [u8; 2],
        percent in 70u32..170,
        noise in prop::collection::vec(-6i32..6, 400),
    ) {
        let cyfral = Cyfral(cyfral);
        for (key, encoder) in [(Key::Metakom(metakom), metakom.encoder()), (Key::Cyfral(cyfral), cyfral.encoder())] {
            let mut pulses = play(encoder, 5);
            for (pulse, noise) in pulses.iter_mut().zip(&noise) {
                *pulse = Pulse::new(pulse.level(), (pulse.length() * percent / 100).saturating_add_signed(*noise));
            }
            let heard = hear(&pulses);
            prop_assert!(heard.len() >= 2 && heard.iter().all(|heard| *heard == key), "{heard:?}");
        }
    }

    #[test]
    fn anything_can_be_fed(pulses in prop::collection::vec((any::<bool>(), any::<u32>()), 0..200)) {
        let mut decoder = Decoder::new();
        for (is_high, length) in pulses {
            decoder.feed(Pulse::new(if is_high { Level::High } else { Level::Low }, length));
        }
    }
}

/// Each byte has a bit that makes its ones even. A key that breaks this is not heard by upstream either.
#[test]
fn a_metakom_with_a_wrong_bit_is_not_heard() {
    for bit in 0..32 {
        let key = Metakom((0x81FF_0003u32 ^ 1 << bit).to_le_bytes());
        assert_eq!(hear(&play(key.encoder(), 5)), []);
    }
}
