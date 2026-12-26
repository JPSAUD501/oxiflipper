// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_ibutton::{Act, Answer, Exchange, Host, Rom, Search, Slot, Speed};
use oxiflipper_signal::Level;
use proptest::prelude::*;

use crate::bus::{script, silence};
use crate::rom;

/// The times from A to J of application note 126, with the numbers in upstream's `one_wire_host.c`.
#[test]
fn each_speed_has_the_times_of_upstream() {
    let speeds = [
        (Speed::Regular, [9, 64, 64, 14, 9, 55, 480, 70, 410]),
        (Speed::Overdrive, [1, 8, 8, 3, 1, 7, 70, 9, 40]),
        (Speed::Tm01x, [5, 80, 70, 10, 5, 70, 740, 140, 410]),
    ];
    for (speed, [a, b, c, d, e, f, h, i, j]) in speeds {
        let mut host = Host::new(Exchange::new(speed).send(&[0b0000_0101]).read(1).pause(1000));
        let mut slots = Vec::new();
        while let Some(slot) = host.slot() {
            // Free before the reset, and there after it. Then the key says 0x0F.
            host.saw(if slots.len() == 1 || slots.len() >= 14 { Level::Low } else { Level::High });
            slots.push(slot);
        }
        let one = Slot { low: a, look: None, rest: b };
        let zero = Slot { low: c, look: None, rest: d };
        let read = Slot { low: a, look: Some(e), rest: f };
        assert_eq!(slots[1], Slot { low: h, look: Some(i), rest: j });
        assert_eq!(slots[2..9], [one, zero, one, zero, zero, zero, zero]);
        assert_eq!(slots[9], Slot { rest: d + 1000, ..zero });
        assert_eq!(slots[10..], [read; 8]);
        assert_eq!(host.outcome().and_then(Option::as_ref).map(|got| got[0]), Some(0x0F));
    }
}

/// Such as a contact that touches the rim.
#[test]
fn a_wire_that_stays_low_has_no_key() {
    let mut host = Host::new(Exchange::new(Speed::Regular));
    let mut looks = 0;
    while host.slot().is_some_and(|slot| slot.low == 0) {
        host.saw(Level::Low);
        looks += 1;
    }
    assert_eq!((looks, host.outcome()), (125, Some(&None)));
}

/// What a wire says on which these keys are searched for, by the rules of the search: each one says its bit and then
/// the opposite, a zero wins, and whoever has another bit than the one that was chosen is quiet.
fn answers(keys: &[Rom]) -> impl FnMut(oxiflipper_ibutton::Op) -> Answer {
    let numbers: Vec<u64> = keys.iter().map(|key| u64::from_le_bytes(key.0)).collect();
    let (mut left, mut at, mut is_opposite) = (Vec::new(), 0, false);
    move |op| match op.act {
        Act::Reset => {
            (left, at, is_opposite) = (numbers.clone(), 0, false);
            Answer::Present(!numbers.is_empty())
        }
        Act::ReadBit => {
            let is_one = left.iter().all(|number| (number >> at & 1 == 1) != is_opposite);
            is_opposite = !is_opposite;
            Answer::Bit(is_one)
        }
        Act::WriteBit(bit) => {
            left.retain(|number| (number >> at & 1 == 1) == bit);
            at += 1;
            Answer::Nothing
        }
        Act::Write(command) => {
            assert_eq!(command, 0xF0);
            Answer::Nothing
        }
        Act::Read => unreachable!("a search reads single bits"),
    }
}

fn found(search: &mut Search, keys: &[Rom]) -> Vec<Rom> {
    std::iter::from_fn(|| script(search, answers(keys)).1).collect()
}

proptest! {
    #[test]
    fn a_search_finds_every_key_once(
        // Few serial numbers, so that many of them start the same.
        serials in prop::collection::btree_set((0u8..4, 0u8..4, any::<u8>()), 0..12),
    ) {
        let mut keys: Vec<Rom> =
            serials.iter().map(|(family, first, last)| rom(*family, [*first, 0, 0, 0, 0, *last])).collect();
        // The order in which the search takes them: where they differ first, the zero.
        keys.sort_by_key(|key| u64::from_le_bytes(key.0).reverse_bits());
        let mut search = Search::new();
        prop_assert_eq!(&found(&mut search, &keys), &keys);
        // And again from the start.
        prop_assert_eq!(&found(&mut search, &keys), &keys);
        // Whoever remembers only a key goes on from it.
        for (at, key) in keys.iter().enumerate() {
            prop_assert_eq!(&found(&mut Search::new().after(*key), &keys), &keys[at..]);
        }
        for family in 0..4 {
            let of_it: Vec<Rom> = keys.iter().copied().filter(|key| key.family() == family).collect();
            prop_assert_eq!(found(&mut Search::family(family), &keys), of_it);
        }
    }
}

#[test]
fn a_search_without_an_answer_finds_nothing() {
    let (ops, found) = script(&mut Search::alarmed(), silence);
    assert_eq!(found, None);
    assert_eq!(ops.iter().map(|op| op.act).collect::<Vec<_>>()[..2], [Act::Reset, Act::Write(0xEC)]);
}
