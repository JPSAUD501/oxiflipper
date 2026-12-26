// SPDX-License-Identifier: GPL-3.0-only

//! What holds for all protocols, whatever comes in.

use oxiflipper_signal::{Level, Pulse};
use oxiflipper_subghz::{Code, Extra, Fact, Key, Maker, Pace, Press, Protocol, Step};
use proptest::prelude::*;

use super::harness;
use crate::support::{codes, hear, press};

fn any_extra() -> impl Strategy<Value = Extra> {
    prop_oneof![
        Just(Extra::None),
        (any::<u32>(), any::<Option<u8>>()).prop_map(|(pulse, guard)| Extra::Pace(Pace { pulse, guard })),
        any::<Option<u32>>().prop_map(|seed| Extra::Maker(Maker { name: None, seed })),
        any::<Option<u32>>().prop_map(Extra::Seed),
        any::<u8>().prop_map(Extra::Checksum),
        any::<u32>().prop_map(Extra::More),
        any::<u64>().prop_map(Extra::FirstHalf),
        any::<u64>().prop_map(Extra::Rest),
        any::<u32>().prop_map(Extra::Held),
        any::<[u8; 14]>().prop_map(Extra::Long),
    ]
}

/// A file can say anything, and its fields can be those of another protocol.
fn any_code() -> impl Strategy<Value = Code> {
    let protocols: Vec<Protocol> = Protocol::all().collect();
    (prop::sample::select(protocols), prop_oneof![0_u16..100, any::<u16>()], any::<u64>(), any_extra())
        .prop_filter_map("it has no such codes", |(protocol, bits, key, extra)| {
            Some(Code::new(protocol, bits, key)?.with(extra))
        })
}

proptest! {
    #[test]
    fn no_code_is_too_strange(code in any_code(), step in any::<i32>(), mode in 0_u32..10) {
        let (code, secret) = harness::secret(&code);
        let mut facts = 0;
        codes().facts(&code, &secret, &mut |_| facts += 1);
        prop_assert!(facts <= Fact::MOST);
        for key in [Key::Ok, Key::Up, Key::Down, Key::Left, Key::Right] {
            for step in [Step::By(step), Step::AroundZero] {
                if let Ok(sending) = press(&code, &Press { key, step, mode }, &secret) {
                    // It ends, and what is left can be sent again.
                    prop_assert!(sending.said.take(100_000).count() < 100_000);
                    prop_assert!(press(&sending.kept, &Press::of(Key::Ok), &secret).is_ok());
                }
            }
        }
    }

    #[test]
    fn no_signal_is_too_strange(lengths in prop::collection::vec((any::<bool>(), prop_oneof![
        any::<u32>(),
        0_u32..5_000,
        prop::sample::select(&[200_u32, 250, 400, 500, 600, 800, 1000, 1200, 4000, 12_000, 16_000, 72_000, 200_000][..]),
    ]), 0..400)) {
        hear(lengths.into_iter().map(|(is_high, length)| {
            Pulse::new(if is_high { Level::High } else { Level::Low }, length)
        }));
    }
}
