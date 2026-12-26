// SPDX-License-Identifier: GPL-3.0-only

//! Both readers with our card. It does what ST's datasheets say, and what it says to Momentum's reader is what that takes
//! for a card.

use oxiflipper_nfc::air::{Harm, meet};
use oxiflipper_nfc::{Dialog, Frame, Technology, Trouble};
use oxiflipper_st25tb::{Chip, Identity, Memory, Model, Place, Reader, Reading, Writing};

use super::{ENDLESS, is_found_by_momentum, own_lines, read_by_momentum, talk_to};
use crate::chance::Chance;
use crate::nfc_base::{hex, text};
use crate::oracle::{Crash, Oracle};
use crate::tally::Tally;

pub fn a_card(chance: &mut Chance) -> Memory {
    let mut uid = [0xD0, 0x02, 0, 0, 0, 0, 0, 0];
    // The four bits that say which chip it is, for each of those that there are.
    uid[2] = chance.pick(&[0x0, 0x3, 0x4, 0x6, 0x7, 0xC, 0xF]) << 2 | chance.below(4) as u8;
    uid[3..].fill_with(|| chance.byte());
    let identity = Identity { uid };
    let model = identity.model().expect("these are known");
    let mut memory = Memory::new(identity, model);
    for place in model.places() {
        let bytes = chance.bytes(4);
        memory.set(place, bytes.try_into().expect("four"));
    }
    memory
}

fn play<D: Dialog<Identity>>(dialog: D, card: &mut Chip) -> (Result<(), Trouble>, D) {
    let mut reader = Reader::new(dialog);
    let is_over = meet(&mut reader, &mut [(Technology::B, card)], |_: &Frame| Harm::None, ENDLESS);
    assert!(is_over, "a reader that never ends");
    (reader.result().expect("it is over"), reader.into_dialog())
}

pub fn readings(oracle: &mut Oracle, chance: &mut Chance, count: usize) -> Tally {
    let mut tally = Tally::new("ST25TB, read whole");
    for _ in 0..count {
        let memory = a_card(chance);
        let name = memory.model.name();
        let mut card = Chip::new(memory.clone());
        let right = own_lines(&text(&memory));

        let (result, reading) = play(Reading::default(), &mut card);
        let is_ours_right = result == Ok(()) && reading.memory() == Some(&memory);
        let is_found = is_found_by_momentum(oracle, "st25tb", &mut card);
        let theirs = read_by_momentum(oracle, "st25tb", &mut card);
        let is_theirs_right = theirs.is_ok_and(|theirs| theirs.is_success && theirs.lines.as_ref() == Some(&right));
        if is_ours_right && is_found && is_theirs_right {
            tally.same(format!("{name}: both are right"));
        } else {
            tally.differ(name, None, || format!("ours {is_ours_right}, found {is_found}, theirs {is_theirs_right}"));
        }
    }
    let mut unknown = Memory::new(Identity { uid: [0xD0, 2, 1 << 2, 1, 2, 3, 4, 5] }, Model::Srix4k);
    unknown.set(Place::Block(0), [1, 2, 3, 4]);
    let mut card = Chip::new(unknown);
    let (result, _) = play(Reading::default(), &mut card);
    let why = match read_by_momentum(oracle, "st25tb", &mut card) {
        Err(Crash(place)) if place.ends_with("st25tb.c:261") && result == Err(Trouble::OtherKind) => {
            Some("a chip that it does not know stops Momentum, and we say that we do not know it")
        }
        _ => None,
    };
    tally.differ("another chip", why, || format!("{result:?}"));
    tally
}

/// Both write a block to the same card, which can have it locked or be allowed to refuse it.
pub fn writings(oracle: &mut Oracle, chance: &mut Chance, count: usize) -> Tally {
    let mut tally = Tally::new("ST25TB, a block written");
    for _ in 0..count {
        let before = a_card(chance);
        let block = chance.pick(&[0, 1, 4, 5, 6, 7, 8, 15]);
        let place = Place::Block(block);
        let old = before.get(place).expect("every one has these");
        // Half of the time it is a small change downwards, which a counter takes too.
        let new = if chance.one_in(2) {
            (u32::from_le_bytes(old) & !(1 << chance.below(32))).to_le_bytes()
        } else {
            chance.bytes(4).try_into().expect("four")
        };

        let mut ours = Chip::new(before.clone());
        let mut wanted = before.clone();
        wanted.set(place, new);
        let (result, writing) = play(Writing::new(wanted, [place]), &mut ours);
        let is_done = writing.done().next().is_some();
        assert!(result == Ok(()) && is_done != writing.refused().next().is_some(), "the card is there all the time");

        let mut theirs = Chip::new(before);
        let answer = talk_to(oracle, &format!("write {block} {}", hex(&new)), &mut theirs);
        let error = answer.ok().and_then(|answer| answer["error"].as_u64());
        // 8 is that what was read back is something else.
        let is_same = matches!((is_done, error), (true, Some(0)) | (false, Some(8)));
        if is_same && ours.memory() == theirs.memory() {
            tally.same(if is_done { "both wrote it" } else { "both say that the card did not take it" });
        } else {
            tally.differ("a block", None, || {
                format!(
                    "{:?} {block}: {} to {}, ours {is_done}, error {error:?}",
                    ours.memory().model,
                    hex(&old),
                    hex(&new)
                )
            });
        }
    }
    tally
}
