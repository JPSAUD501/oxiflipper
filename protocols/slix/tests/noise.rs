// SPDX-License-Identifier: GPL-3.0-only

//! Our reader and our tags with each other, through air that loses and damages what they say. That they agree proves
//! nothing about other tags. Where Momentum has the same command, `momentum.rs` is for that, and the numbers of the
//! others are those of the datasheet.

use oxiflipper_iso15693::{Card, Orders, Refusal};
use oxiflipper_nfc::air::{Harm, meet};
use oxiflipper_nfc::{Card as _, Checksum, Dialog, Frame, Reply, Session, Technology, Trouble};
use oxiflipper_slix::{
    Chip, Condition, Knowing, Model, Nxp, Opening, Order, Password, Reader, Reading, Slix, TONIEBOX,
};
use proptest::prelude::*;

type Tag = Card<[u8; 480]>;

const SLIX: [u8; 8] = [0xE0, 0x04, 0x01, 0x10, 1, 2, 3, 4];
const SLIX2: [u8; 8] = [0xE0, 0x04, 0x01, 0x08, 1, 2, 3, 4];
const SLIX_S: [u8; 8] = [0xE0, 0x04, 0x02, 0x00, 1, 2, 3, 4];
const SLIX_L: [u8; 8] = [0xE0, 0x04, 0x03, 0x00, 1, 2, 3, 4];

fn tag(uid: [u8; 8], blocks: u16) -> Tag {
    let mut tag = Tag::new();
    tag.uid = uid;
    (tag.dsfid, tag.afi, tag.ic) = (Some(0), Some(0), Some(1));
    tag.format(blocks, 4);
    for at in 0..blocks {
        assert!(tag.write(at, &[at as u8, 1, 2, 3]));
    }
    tag
}

fn chip<'a>(card: &'a mut Tag, slix: &'a mut Slix) -> Chip<'a> {
    let model = Model::of(card.uid).expect("a SLIX");
    Chip::with(card, Nxp::new(model, slix, 0x1234_5678))
}

fn talk<C, D>(mut reader: Session<C, D>, chip: &mut Chip<'_>, harm: impl FnMut(&Frame) -> Harm) -> Session<C, D>
where
    C: oxiflipper_nfc::Choosing,
    D: Dialog<C::Identity>,
{
    assert!(meet(&mut reader, &mut [(Technology::V, chip)], harm, 20_000));
    reader
}

fn harm() -> impl Strategy<Value = Harm> {
    prop_oneof![Just(Harm::Lose), Just(Harm::Break), (0..400_usize).prop_map(Harm::Flip)]
}

/// What the tag answers to a question, both without their checksum.
fn answer(chip: &mut Chip<'_>, question: &[u8]) -> Option<Vec<u8>> {
    let mut frame = Frame::new();
    frame.extend(question);
    frame.push_checksum(Checksum::B);
    match chip.heard(&frame) {
        Reply::Send { frame, .. } => Some(frame.checked(Checksum::B).expect("a right one").to_vec()),
        _ => None,
    }
}

#[test]
fn a_hidden_tag_is_opened_and_read() {
    for uid in [SLIX_S, SLIX_L, SLIX2] {
        let (mut card, mut slix) = (tag(uid, 8), Slix::new());
        slix.is_private = true;
        slix.set_password(Password::Privacy, [0x7F, 0xFD, 0x6E, 0x5B]);
        slix.has_eas = true;
        let theirs = (card.clone(), slix.clone());
        let mut chip = chip(&mut card, &mut slix);

        // Without the right password it is known to be there.
        let wrong = Reader::looking_for(Opening::with(&[[1; 4]]), ());
        assert_eq!(talk(wrong, &mut chip, |_| Harm::None).result(), Some(Err(Trouble::Silent)));

        let (mut card, mut slix) = (Tag::new(), Slix::new());
        let passwords = [[1; 4], TONIEBOX[1], TONIEBOX[0]];
        let reader = Reader::looking_for(Opening::with(&passwords), Reading::new(&mut card, &mut slix));
        let reader = talk(reader, &mut chip, |_| Harm::None);
        assert_eq!(reader.result(), Some(Ok(())));
        assert_eq!(reader.identity().and_then(|card| card.password), Some(TONIEBOX[0]));
        assert_eq!((card, slix), (theirs.0, Slix { is_private: false, ..theirs.1 }));
    }
    let nobody = Reader::looking_for(Opening::with(&TONIEBOX), ());
    let mut nobody = nobody;
    assert!(meet(&mut nobody, &mut [], |_| Harm::None, 100));
    assert_eq!(nobody.result(), Some(Err(Trouble::Gone)));
}

/// Wherever it leaves, the reading ends well only with all of it. A card has no place that says that its locks and its
/// signature are not known.
#[test]
fn a_tag_that_leaves_is_never_whole() {
    let (mut there, mut its) = (tag(SLIX2, 40), Slix::new());
    its.signature = Some([7; 32]);
    let whole = (there.clone(), its.clone());
    for steps in 1.. {
        let (mut card, mut slix) = (Tag::new(), Slix::new());
        let mut reader = Reader::new(Reading::new(&mut card, &mut slix));
        let mut chip = chip(&mut there, &mut its);
        meet(&mut reader, &mut [(Technology::V, &mut chip)], |_| Harm::None, steps);
        assert!(meet(&mut reader, &mut [], |_| Harm::None, 100));
        if reader.result() == Some(Ok(())) {
            assert_eq!((card, slix), whole);
            break;
        }
        assert_eq!(reader.result(), Some(Err(Trouble::Gone)), "after {steps}");
    }
}

#[test]
fn what_is_behind_a_password_is_read_with_it() {
    let (mut card, mut slix) = (tag(SLIX2, 80), Slix::new());
    slix.set_password(Password::Read, [1, 2, 3, 4]);
    (slix.pointer, slix.condition) = (32, Condition(0x10));
    slix.signature = Some([7; 32]);
    let theirs = card.clone();
    let mut chip = chip(&mut card, &mut slix);

    let (mut card, mut slix) = (Tag::new(), Slix::new());
    let reader = talk(Reader::new(Reading::new(&mut card, &mut slix)), &mut chip, |_| Harm::None);
    assert_eq!(reader.result(), Some(Ok(())));
    // The counter is the last block, and is not behind the password.
    assert!(card.missing().eq(32..79));
    assert_eq!((slix.pointer, slix.condition, slix.signature), (32, Condition(0x10), Some([7; 32])));

    let passwords = [(Password::Read, [1, 2, 3, 4])];
    let knowing = Knowing::new(&passwords, Reading::new(&mut card, &mut slix));
    let reader = talk(Reader::new(knowing), &mut chip, |_| Harm::None);
    assert_eq!(reader.result(), Some(Ok(())));
    assert_eq!(card, theirs);

    let passwords = [(Password::Read, [4, 3, 2, 1])];
    let reader = talk(Reader::new(Knowing::new(&passwords, ())), &mut chip, |_| Harm::None);
    assert_eq!((reader.result(), reader.dialog().wrong()), (Some(Err(Trouble::Silent)), Some(Password::Read)));
}

#[test]
fn a_tag_is_told_what_to_do() {
    let (mut card, mut slix) = (tag(SLIX2, 80), Slix::new());
    let mut chip = chip(&mut card, &mut slix);
    let first = Password::ALL.map(|password| (password, password.first()));
    let orders = [
        Order::SetEas(true).into(),
        Order::Protect { pointer: 8, condition: Condition(0x33) }.into(),
        Order::WritePassword(Password::Read, [1, 2, 3, 4]).into(),
    ];
    let knowing = Knowing::new(&first, Orders::new(&orders)).and_hide(Password::Privacy.first());
    let reader = talk(Reader::new(knowing), &mut chip, |_| Harm::None);
    assert_eq!((reader.result(), reader.dialog().then().done(), reader.dialog().is_hidden()), (Some(Ok(())), 3, true));
    let expected = Slix { has_eas: true, is_private: true, pointer: 8, condition: Condition(0x33), ..Slix::new() };
    assert_eq!(slix.password(Password::Read), [1, 2, 3, 4]);
    slix.set_password(Password::Read, Password::Read.first());
    assert_eq!(slix, expected);
}

#[test]
fn orders_without_the_password_are_refused() {
    let (mut card, mut slix) = (tag(SLIX2, 80), Slix::new());
    let mut chip = chip(&mut card, &mut slix);
    let orders = [Order::WritePassword(Password::Read, [1, 2, 3, 4]).into()];
    let reader = talk(Reader::new(Orders::new(&orders)), &mut chip, |_| Harm::None);
    assert_eq!((reader.dialog().done(), reader.dialog().refusal()), (0, Some(Refusal::Unknown)));
}

/// The gate of a shop, with the questions and answers of the datasheet.
#[test]
fn a_gate_rings() {
    let (mut card, mut slix) = (tag(SLIX, 28), Slix::new());
    let mut chip = chip(&mut card, &mut slix);
    assert_eq!(answer(&mut chip, &[0x02, 0xA5, 0x04]), None);
    assert_eq!(answer(&mut chip, &[0x02, 0xA2, 0x04]), Some(vec![0]));
    let alarm = answer(&mut chip, &[0x02, 0xA5, 0x04]).expect("it rings");
    // The datasheet has it bit by bit, the lowest one first.
    let bits: String = alarm[1..].iter().map(|byte| format!("{:08b}", byte.reverse_bits())).collect();
    assert!(bits.starts_with("1111010011001101010001100000111010101011"));
    assert!(bits.ends_with("100010110100100010100101010011101110110011110111"));
    // Only a tag with this number of the shop.
    assert_eq!(answer(&mut chip, &[0x02, 0xA7, 0x04, 0x12, 0x34]), Some(vec![0]));
    assert_eq!(answer(&mut chip, &[0x42, 0xA5, 0x04, 0]), Some(vec![0, 0x12, 0x34]));
    assert_eq!(answer(&mut chip, &[0x42, 0xA5, 0x04, 8, 0x12]), Some(alarm.clone()));
    assert_eq!(answer(&mut chip, &[0x42, 0xA5, 0x04, 16, 0x12, 0x35]), None);
    assert_eq!(answer(&mut chip, &[0x02, 0xA4, 0x04]), Some(vec![0]));
    assert_eq!(answer(&mut chip, &[0x02, 0xA3, 0x04]), None);
    assert_eq!(answer(&mut chip, &[0x02, 0xA5, 0x04]), Some(alarm));
}

/// A search that asks for blocks, with the example of the datasheet: of 16 slots, and with 30 bits known, so that
/// 4 bytes are not.
#[test]
fn a_search_can_ask_for_blocks() {
    let (mut card, mut slix) = (tag(SLIX2, 80), Slix::new());
    let mut chip = chip(&mut card, &mut slix);
    let known = 30;
    let mask = [4, 3, 2, 1];
    let mut question = vec![0x46, 0xA0, 0x04, known];
    question.extend(mask);
    question.extend([78, 9]);
    let blocks = [78, 1, 2, 3, 79, 1, 2, 3];
    assert_eq!(answer(&mut chip, &question), Some([&[0, 0x08, 0x01, 0x04, 0xE0][..], &blocks].concat()));
    // Without the option, and quiet after it until it is selected.
    let quiet = [0x26, 0xA0, 0x04, 0x80, 0x50];
    assert_eq!(answer(&mut chip, &quiet), Some(vec![0]));
    assert_eq!(answer(&mut chip, &quiet), None);
    chip.field_lost();
    assert_eq!(answer(&mut chip, &quiet), None);
    assert_eq!(answer(&mut chip, &[0x26, 0xA0, 0x04, 0x80, 0x70]), Some(vec![0]));
    chip.maker_mut().has_rested();
    assert_eq!(answer(&mut chip, &quiet), Some(vec![0]));

    let (mut card, mut slix) = (tag(SLIX_S, 40), Slix::new());
    let mut chip = self::chip(&mut card, &mut slix);
    let pages = answer(&mut chip, &[0x26, 0xB0, 0x04, 0, 9, 5]).expect("the last page");
    assert_eq!(pages, [0, 0, 36, 1, 2, 3, 37, 1, 2, 3, 38, 1, 2, 3, 39, 1, 2, 3]);
}

/// What the reader makes of the tag, and what the tag has.
fn read(uid: [u8; 8], harm: impl FnMut(&Frame) -> Harm) -> (Tag, Slix, Tag, Slix) {
    let (mut card, mut slix) = (tag(uid, 20), Slix::new());
    slix.has_eas = true;
    if uid == SLIX2 {
        slix.signature = Some([7; 32]);
        (slix.pointer, slix.condition) = (18, Condition(2));
    }
    let theirs = (card.clone(), slix.clone());
    let mut chip = chip(&mut card, &mut slix);
    let (mut card, mut slix) = (Tag::new(), Slix::new());
    talk(Reader::new(Reading::new(&mut card, &mut slix)), &mut chip, harm);
    (card, slix, theirs.0, theirs.1)
}

#[test]
fn what_was_lost_is_not_what_a_tag_does_not_have() {
    // Information, signature and the gate.
    for command in [0xAB, 0xBD, 0xA5] {
        for harm in [Harm::Break, Harm::Lose] {
            let (mut is_next, mut left) = (false, if harm == Harm::Lose { 3 } else { 100 });
            let (_, slix, _, theirs) = read(SLIX2, |frame| {
                let is_answer = core::mem::replace(&mut is_next, frame.bytes().get(1) == Some(&command));
                if !is_answer || left == 0 {
                    return Harm::None;
                }
                left -= 1;
                harm
            });
            // Silence is believed only from a tag that is still there and was asked again.
            assert_eq!(slix.has_lost, harm == Harm::Break, "{command:02X} {harm:?}");
            assert!(slix.has_lost || slix == theirs, "{command:02X} {harm:?}");
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(1000))]

    /// However bad the air is, no fact is ever a wrong one.
    #[test]
    fn nothing_wrong_is_ever_believed(
        is_private: bool,
        harms in prop::collection::vec(prop_oneof![3 => Just(Harm::None), 1 => harm()], 0..200),
    ) {
        let (mut card, mut slix) = (tag(SLIX2, 20), Slix::new());
        slix.is_private = is_private;
        slix.signature = Some([7; 32]);
        slix.set_password(Password::Privacy, TONIEBOX[0]);
        let theirs = (card.clone(), slix.clone());
        let mut chip = chip(&mut card, &mut slix);
        let (mut card, mut slix) = (Tag::new(), Slix::new());
        let mut harms = harms.into_iter();
        let reader = Reader::looking_for(Opening::with(&TONIEBOX), Reading::new(&mut card, &mut slix));
        let reader = talk(reader, &mut chip, |_| harms.next().unwrap_or(Harm::None));
        if let Some(found) = reader.identity() {
            prop_assert_eq!(found.tag.uid, SLIX2);
            prop_assert!(found.password.is_none_or(|password| password == TONIEBOX[0]));
        }
        for at in 0..card.kept() {
            let ours = card.block(at).expect("it is kept");
            prop_assert!(!ours.is_read || theirs.0.block(at).is_some_and(|block| block.data == ours.data));
        }
        prop_assert!(slix.signature.is_none() || slix.signature == theirs.1.signature);
    }

    /// The harms are fewer than the times that a question is asked: nobody can tell a tag that is silent from one of which
    /// every answer is lost.
    #[test]
    fn a_loss_is_no_answer(
        which in 0..4_usize,
        harms in prop::collection::vec((0..60_usize, harm()), 0..6),
        leaves in prop::option::of(0..60_usize),
    ) {
        let mut at = 0;
        let (card, slix, their_card, their_slix) = read([SLIX, SLIX_S, SLIX_L, SLIX2][which], |_| {
            at += 1;
            if leaves.is_some_and(|leaves| at > leaves) {
                return Harm::Lose;
            }
            harms.iter().find(|(place, _)| *place == at).map_or(Harm::None, |(_, harm)| *harm)
        });
        if card.uid == their_card.uid {
            prop_assert!(slix.has_lost || slix == their_slix);
            prop_assert!(!card.is_whole() || card == their_card);
        }
    }

    /// Whatever is in the field, a tag neither stops nor says anything longer than a frame.
    #[test]
    fn a_tag_takes_any_frame(
        which in 0..4_usize,
        frames in prop::collection::vec((any::<u8>(), 0x20..0xC0_u8, prop::collection::vec(any::<u8>(), 0..14)), 1..60),
    ) {
        let uid = [SLIX, SLIX_S, SLIX_L, SLIX2][which];
        let (mut card, mut slix) = (tag(uid, 80), Slix::new());
        slix.takes_any_password = true;
        let mut chip = chip(&mut card, &mut slix);
        for (flags, command, rest) in frames {
            let mut question = vec![flags & 0x77, command];
            if command >= 0xA0 {
                question.push(0x04);
            }
            question.extend(rest);
            answer(&mut chip, &question);
            chip.heard(&Frame::new());
        }
    }
}
