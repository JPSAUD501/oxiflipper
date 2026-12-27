// SPDX-License-Identifier: GPL-3.0-only

//! Our reader and our tags with each other, through air that loses and damages what they say. That they agree proves
//! nothing about other tags: `momentum.rs` is for that.

use oxiflipper_iso15693::{
    Card, Chip, Everyone, Identity, Loading, Order, Orders, Outcome, Reader, Reading, Refusal, Saving, Writing,
};
use oxiflipper_nfc::air::{Harm, meet};
use oxiflipper_nfc::file::{load, save};
use oxiflipper_nfc::{Checksum, Dialog, Frame, Protocol, Reply, Technology, Trouble};
use proptest::prelude::*;

type Tag = Card<[u8; 2048]>;

fn tag(uid: [u8; 8], blocks: u16, size: u8) -> Tag {
    let mut tag = Tag::new();
    tag.uid = uid;
    (tag.dsfid, tag.afi, tag.ic) = (Some(0x12), Some(0x34), Some(0x56));
    tag.format(blocks, size);
    for at in 0..tag.kept() {
        let bytes: Vec<u8> = (0..size).map(|byte| (at as u8).wrapping_mul(7) ^ byte).collect();
        assert!(tag.write(at, &bytes));
        tag.set_security(at, u8::from(at % 5 == 0));
    }
    tag
}

const UID: [u8; 8] = [0xE0, 0x07, 1, 2, 3, 4, 5, 6];

fn talk<D: Dialog<Identity>>(dialog: D, tags: &mut [Tag], harm: impl FnMut(&Frame) -> Harm) -> Reader<D> {
    let mut chips: Vec<_> = tags.iter_mut().map(|tag| Chip::new(tag)).collect();
    let mut field: Vec<_> =
        chips.iter_mut().map(|chip| (Technology::V, chip as &mut dyn oxiflipper_nfc::Card)).collect();
    let mut reader = Reader::new(dialog);
    assert!(meet(&mut reader, &mut field, harm, 20_000));
    reader
}

fn harm() -> impl Strategy<Value = Harm> {
    prop_oneof![Just(Harm::Lose), Just(Harm::Break), (0..400_usize).prop_map(Harm::Flip)]
}

/// A tag that does not say how much memory it has. It refuses the question, or is silent, and then it is also silent about a
/// block that it does not have.
struct Quiet<'a> {
    chip: Chip<'a>,
    is_silent: bool,
    refusal: Frame,
}

const INFO: u8 = 0x2B;
const LONG_INFO: u8 = 0x3B;
const READ: u8 = 0x20;
const SECURITY: u8 = 0x2C;

impl oxiflipper_nfc::Card for Quiet<'_> {
    fn heard(&mut self, frame: &Frame) -> Reply<'_> {
        let is_about_it = matches!(frame.bytes().get(1), Some(&(INFO | LONG_INFO)));
        let reply = self.chip.heard(frame);
        let Reply::Send { frame, after, .. } = reply else { return reply };
        if !is_about_it && frame.bytes().first().is_none_or(|flags| flags & 1 == 0) {
            return reply;
        }
        if self.is_silent {
            return Reply::Silence;
        }
        self.refusal.clear();
        self.refusal.extend(&[1, 0x0F]);
        self.refusal.push_checksum(Checksum::B);
        Reply::Send { frame: &self.refusal, after, is_last: false }
    }

    fn field_lost(&mut self) {
        self.chip.field_lost();
    }
}

fn read_quiet(card: &mut Card, tag: &mut Tag, is_silent: bool, harm: impl FnMut(&Frame) -> Harm) {
    let mut quiet = Quiet { chip: Chip::new(tag), is_silent, refusal: Frame::new() };
    let mut reader = Reader::new(Reading::new(card));
    assert!(meet(&mut reader, &mut [(Technology::V, &mut quiet)], harm, 50_000));
}

/// Breaks what comes after each question that starts like this and ends like that, before its checksum.
fn breaking(command: u8, last: Option<u8>) -> impl FnMut(&Frame) -> Harm {
    let mut is_next = false;
    move |frame| {
        if core::mem::take(&mut is_next) {
            return Harm::Break;
        }
        let question = frame.bytes();
        is_next = question.get(1) == Some(&command)
            && question.len() > 10
            && last.is_none_or(|last| question[question.len() - 3] == last);
        Harm::None
    }
}

fn text(card: &Card) -> String {
    let saving = Saving::new(card);
    let mut writer = save(&saving);
    let mut text = Vec::new();
    let mut piece = [0; 64];
    loop {
        match writer.fill(&mut piece) {
            0 => return String::from_utf8(text).expect("a file is text"),
            count => text.extend_from_slice(&piece[..count]),
        }
    }
}

/// What is called whole is all that the tag gave, and the file says the same.
fn check(card: &Card, tag: &Tag) {
    let mut again = Tag::new();
    load(text(card).as_bytes(), Protocol::Iso15693_3, &mut Loading::new(&mut again)).expect("it is ours");
    assert_eq!((again.is_whole(), text(&again)), (card.is_whole(), text(card)));
    if card.is_whole() {
        let mut tag = tag.clone();
        (tag.dsfid, tag.afi, tag.ic) = (card.dsfid, card.afi, card.ic);
        assert_eq!(*card, *tag);
    }
}

#[test]
fn a_block_that_was_lost_is_not_the_end_of_the_tag() {
    let mut tag = tag(UID, 8, 4);
    let mut card = Tag::new();
    read_quiet(&mut card, &mut tag, false, breaking(READ, Some(3)));
    assert_eq!((card.blocks(), card.missing().collect::<Vec<_>>()), (8, vec![3]));
    check(&card, &tag);
}

/// One that is large leaves out how large it is until it is asked another way.
#[test]
fn a_tag_that_says_nothing_about_itself_is_not_the_same_as_one_that_was_not_heard() {
    let mut tags = [tag(UID, 300, 4)];
    let mut card = Tag::new();
    talk(Reading::new(&mut card), &mut tags, breaking(LONG_INFO, None));
    assert_eq!((card.blocks(), card.missing().count(), card.is_whole()), (256, 0, false));
    check(&card, &tags[0]);
    for is_silent in [false, true] {
        let mut tag = tag(UID, 9, 4);
        read_quiet(&mut card, &mut tag, is_silent, |_| Harm::None);
        assert_eq!((card.blocks(), card.is_whole()), (9, true));
    }
}

#[test]
fn locks_that_were_lost_are_not_open() {
    let mut tags = [tag(UID, 40, 4)];
    let mut card = Tag::new();
    talk(Reading::new(&mut card), &mut tags, breaking(SECURITY, None));
    assert_eq!((card.missing().count(), card.is_whole()), (0, false));
    check(&card, &tags[0]);
}

#[test]
fn a_tag_that_leaves_is_not_whole() {
    let mut tag = tag(UID, 20, 4);
    for leaves in 0..50 {
        let mut card = Tag::new();
        let mut chip = Chip::new(&mut tag);
        let mut reader = Reader::new(Reading::new(&mut card));
        if !meet(&mut reader, &mut [(Technology::V, &mut chip)], |_| Harm::None, leaves) {
            assert!(meet(&mut reader, &mut [], |_| Harm::None, 1000));
        }
        let is_found = reader.identity().is_some();
        if is_found {
            check(&card, &tag);
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(1000))]

    #[test]
    fn a_tag_is_read_whole(blocks in 1..=300_u16, size in 1..=4_u8) {
        let mut tags = [tag(UID, blocks, size)];
        let mut card = Tag::new();
        let reader = talk(Reading::new(&mut card), &mut tags, |_| Harm::None);
        prop_assert_eq!(reader.result(), Some(Ok(())));
        prop_assert!(reader.dialog().knows_locks());
        prop_assert_eq!(&card, &tags[0]);
    }

    /// However bad the air is, no block is ever a wrong one, and what is missing says so.
    #[test]
    fn nothing_wrong_is_ever_believed(
        blocks in 1..=40_u16,
        harms in prop::collection::vec(prop_oneof![2 => Just(Harm::None), 1 => harm()], 0..200),
    ) {
        let mut tags = [tag(UID, blocks, 4)];
        let mut card = Tag::new();
        let mut harms = harms.into_iter();
        talk(Reading::new(&mut card), &mut tags, |_| harms.next().unwrap_or(Harm::None));
        for at in 0..card.kept() {
            let ours = card.block(at).expect("it is kept");
            prop_assert!(!ours.is_read || tags[0].block(at).is_some_and(|block| block.data == ours.data));
        }
    }

    /// The harms are fewer than the times that a question is asked: nobody can tell a tag that is silent from one of which
    /// every answer is lost.
    #[test]
    fn a_loss_is_no_answer(
        blocks in 1..=40_u16,
        is_silent in prop::option::of(any::<bool>()),
        harms in prop::collection::vec((0..100_usize, harm()), 0..6),
        leaves in prop::option::of(0..100_usize),
    ) {
        let mut tags = [tag(UID, blocks, 4)];
        let mut card = Tag::new();
        let mut at = 0;
        let harm = |_: &Frame| {
            at += 1;
            if leaves.is_some_and(|leaves| at > leaves) {
                return Harm::Lose;
            }
            harms.iter().find(|(place, _)| *place == at).map_or(Harm::None, |(_, harm)| *harm)
        };
        match is_silent {
            Some(is_silent) => read_quiet(&mut card, &mut tags[0], is_silent, harm),
            None => { talk(Reading::new(&mut card), &mut tags, harm); }
        }
        if card.uid == UID {
            check(&card, &tags[0]);
        }
    }

    /// What a writing says about a tag is what the tag has, whatever was lost.
    #[test]
    fn what_was_written_is_there(
        harms in prop::collection::vec(prop_oneof![3 => Just(Harm::None), 1 => harm()], 0..200),
    ) {
        let image = tag([0; 8], 12, 4);
        let mut blank = Tag::new();
        blank.uid = UID;
        blank.format(12, 4);
        for at in 0..12 {
            blank.write(at, &[0; 4]);
        }
        blank.lock(3);
        blank.lock(7);
        let mut tags = [blank];
        let mut harms = harms.into_iter();
        let reader = talk(Writing::new(&image), &mut tags, |_| harms.next().unwrap_or(Harm::None));
        let right = (0..12).filter(|at| tags[0].block(*at).map(|block| block.data) == image.block(*at).map(|block| block.data));
        let Outcome { written, same, failed, first } = reader.dialog().outcome();
        prop_assert!(usize::from(written + same) <= right.count());
        if reader.result() == Some(Ok(())) {
            prop_assert_eq!(written + same + failed, 12);
            prop_assert!(first.is_some() && failed >= 2);
        }
    }

    /// Whatever is in the field, a tag neither stops nor says anything longer than a frame.
    #[test]
    fn a_tag_takes_any_frame(frames in prop::collection::vec((any::<u8>(), 0..0x40_u8, prop::collection::vec(any::<u8>(), 0..40)), 1..60)) {
        use oxiflipper_nfc::Card as _;
        let mut card = tag(UID, 300, 4);
        let mut chip = Chip::new(&mut card);
        for (flags, command, rest) in frames {
            let mut frame = Frame::new();
            frame.extend(&[flags, command]);
            frame.extend(&rest);
            frame.push_checksum(oxiflipper_nfc::Checksum::B);
            chip.heard(&frame);
            chip.heard(&Frame::new());
        }
    }

    /// A reader always ends with one tag, whole, and can find all of them.
    #[test]
    fn everyone_is_found(uids in prop::collection::hash_set(any::<[u8; 6]>().prop_map(|uid| uid.map(|byte| byte & 0x11)), 1..8)) {
        let uid = |uid: &[u8; 6]| [0xE0, 0x04, uid[0], uid[1], uid[2], uid[3], uid[4], uid[5]];
        let mut tags: Vec<Tag> = uids.iter().map(|six| tag(uid(six), 2, 4)).collect();
        let reader = talk((), &mut tags, |_| Harm::None);
        prop_assert_eq!(reader.result(), Some(Ok(())));
        let found = reader.identity().expect("it was found").uid;
        prop_assert!(tags.iter().any(|tag| tag.uid == found));

        let reader = talk(Everyone::<8>::default(), &mut tags, |_| Harm::None);
        prop_assert_eq!(reader.result(), Some(Ok(())));
        let mut found: Vec<_> = reader.dialog().found().map(|tag| tag.uid).collect();
        let mut all: Vec<_> = tags.iter().map(|tag| tag.uid).collect();
        found.sort();
        all.sort();
        prop_assert_eq!(found, all);
        prop_assert!(!reader.dialog().has_more());
    }
}

/// Loses and breaks each frame of a reading, one at a time. All of it has to come through anyway.
#[test]
fn one_lost_frame_never_leaves_a_hole() {
    let mut tags = [tag(UID, 6, 4)];
    let mut read = |harmed: Option<(usize, Harm)>| {
        let mut card = Tag::new();
        let mut count = 0;
        let reader = talk(Reading::new(&mut card), &mut tags, |_| {
            count += 1;
            harmed.filter(|(at, _)| *at == count).map_or(Harm::None, |(_, harm)| harm)
        });
        assert_eq!(reader.result(), Some(Ok(())), "{harmed:?}");
        assert_eq!(card, tags[0], "{harmed:?}");
        count
    };
    let frames = read(None);
    for at in 1..=frames {
        read(Some((at, Harm::Lose)));
        read(Some((at, Harm::Break)));
    }
}

#[test]
fn a_tag_that_leaves_keeps_what_was_read() {
    let mut there = tag(UID, 20, 4);
    let mut chip = Chip::new(&mut there);
    let mut card = Tag::new();
    let mut reader = Reader::new(Reading::new(&mut card));
    assert!(!meet(&mut reader, &mut [(Technology::V, &mut chip)], |_| Harm::None, 10));
    assert!(meet(&mut reader, &mut [], |_| Harm::None, 100));
    assert_eq!(reader.result(), Some(Err(Trouble::Gone)));
    let left = reader.dialog().card();
    let missing = left.missing().count();
    assert!(left.blocks() == 20 && missing > 5 && missing < 20, "{missing}");
}

/// Wherever it leaves, the reading ends well only with all of it. The locks come last, and a card has no place that says
/// that they are not known.
#[test]
fn a_tag_that_leaves_is_never_whole() {
    let mut there = tag(UID, 40, 4);
    let whole = there.clone();
    for steps in 1.. {
        let mut card = Tag::new();
        let mut reader = Reader::new(Reading::new(&mut card));
        meet(&mut reader, &mut [(Technology::V, &mut Chip::new(&mut there))], |_| Harm::None, steps);
        assert!(meet(&mut reader, &mut [], |_| Harm::None, 100));
        if reader.result() == Some(Ok(())) {
            assert_eq!(card, whole);
            break;
        }
        assert_eq!(reader.result(), Some(Err(Trouble::Gone)), "after {steps}");
    }
}

/// A tag that has never heard of the question for its locks says nothing to it, and is read all the same.
#[test]
fn a_tag_without_that_question_is_read() {
    let mut tags = [tag(UID, 40, 4)];
    let mut card = Tag::new();
    let security = |frame: &Frame| matches!(frame.bytes(), [0x22, 0x2C, ..]);
    let reader =
        talk(Reading::new(&mut card), &mut tags, |frame| if security(frame) { Harm::Lose } else { Harm::None });
    assert_eq!(reader.result(), Some(Ok(())));
    assert!(!reader.dialog().knows_locks() && card.is_whole());
}

/// The tag from before is taken away in the middle, and another one is there.
#[test]
fn two_tags_are_never_mixed() {
    let mut first = tag(UID, 20, 4);
    let mut second = tag([0xE0, 7, 9, 9, 9, 9, 9, 9], 20, 4);
    let mut card = Tag::new();
    let mut reader = Reader::new(Reading::new(&mut card));
    meet(&mut reader, &mut [(Technology::V, &mut Chip::new(&mut first))], |_| Harm::None, 10);
    assert!(meet(&mut reader, &mut [(Technology::V, &mut Chip::new(&mut second))], |_| Harm::None, 100));
    assert_eq!(reader.result(), Some(Err(Trouble::OtherCard)));
}

#[test]
fn orders_are_carried_out_up_to_the_first_refusal() {
    let mut tags = [tag(UID, 300, 4)];
    let orders = [
        Order::write_afi(0x99),
        Order::lock_afi(),
        Order::lock_block(1),
        Order::lock_block(299),
        Order::write_afi(0),
        Order::write_dsfid(7),
    ];
    let reader = talk(Orders::new(&orders), &mut tags, |_| Harm::None);
    assert_eq!((reader.dialog().done(), reader.dialog().refusal()), (4, Some(Refusal::Locked)));
    let [tag] = &tags;
    assert_eq!((tag.afi, tag.is_afi_locked, tag.dsfid), (Some(0x99), true, Some(0x12)));
    assert!([1, 299].iter().all(|at| tag.block(*at).is_some_and(|block| block.is_locked())));
}
