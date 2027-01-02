// SPDX-License-Identifier: GPL-3.0-only

//! Our reader and our writer with our own tag, through air that loses and damages what they say. That they agree proves
//! nothing about other tags: `momentum.rs` is for that.

use oxiflipper_nfc::air::{Harm, meet};
use oxiflipper_nfc::file::{load, save};
use oxiflipper_nfc::{Card as Chip, Checksum, Frame, Protocol, Reply, Technology, Trouble, a};
use oxiflipper_ultralight::{Card, Counters, Emulated, Loading, Login, Model, Reading, Secret, Writing};
use proptest::prelude::*;

const PASSWORD: [u8; 4] = [1, 2, 3, 4];

fn field<'a>(chip: &'a mut a::Chip<Emulated<'_>>) -> [(Technology, &'a mut dyn Chip); 1] {
    [(Technology::A, chip)]
}

/// Reads into this card, with a secret or without, and says how it ended.
fn read(into: &mut Card, tag: &mut Card, secret: Option<Secret>, harm: impl FnMut(&Frame) -> Harm) -> Ending {
    let dialog = Reading::new(into);
    let mut reader = a::Reader::new(match secret {
        Some(secret) => dialog.open_with(secret),
        None => dialog,
    });
    let mut chip = a::Chip::new(tag.identity, Emulated::new(tag, 99));
    assert!(meet(&mut reader, &mut field(&mut chip), harm, 20_000), "it never ends");
    Ending { result: reader.result().expect("it is over"), login: reader.dialog().login() }
}

#[derive(PartialEq, Eq, Debug)]
struct Ending {
    result: Result<(), Trouble>,
    login: Login,
}

fn model() -> impl Strategy<Value = Model> {
    prop::sample::select(Model::ALL.to_vec())
}

/// A tag with something on every page for whoever uses it, a password and a key.
fn tag(model: Model, seed: u8, guarded: Option<(u8, bool)>) -> Card {
    let mut card = Card::new();
    card.renew(model, false, [seed; 6]);
    for (count, at) in model.user_pages().into_iter().flatten().enumerate() {
        card.set(at, [seed ^ count as u8, 7, (count >> 8) as u8, 1]);
    }
    if model.has_signature() {
        card.signature = [seed | 1; 32];
    }
    let (first, guards_reading) = guarded.unwrap_or((0xFF, false));
    if let Some(settings) = model.settings() {
        card.set(settings, [0, 0, 0, first]);
        card.set(settings + 1, [u8::from(guards_reading) << 7, 5, 0, 0]);
        card.set(settings + 2, PASSWORD);
        card.set(settings + 3, [0xAA, 0xBB, 0, 0]);
        if model.is_plus() && guarded.is_some() {
            // The second sector needs the password too.
            card.set(settings + 4, [8, 0, 0, 0]);
        }
    } else if model == Model::UltralightC && guarded.is_some() {
        card.set(42, [first, 0, 0, 0]);
        card.set(43, [u8::from(!guards_reading), 0, 0, 0]);
    }
    card
}

fn secret(card: &Card) -> Option<Secret> {
    match card.model() {
        Model::UltralightC => card.key().map(|key| Secret::Key { key, random: [3; 8] }),
        model => model.settings().map(|_| Secret::Password(PASSWORD)),
    }
}

/// What a reader can know of a tag: a counter that has no command stays out of it.
fn assert_same(read: &Card, tag: &Card) -> Result<(), TestCaseError> {
    let pages = |card: &Card| (0..card.total()).map(|at| card.page(at)).collect::<Vec<_>>();
    prop_assert_eq!(pages(read), pages(tag));
    prop_assert_eq!((read.model(), read.version, read.signature), (tag.model(), tag.version, tag.signature));
    if tag.model().counters() == Counters::Three {
        prop_assert_eq!((read.counters, read.tearing), (tag.counters, tag.tearing));
    }
    Ok(())
}

fn harm() -> impl Strategy<Value = Harm> {
    prop_oneof![Just(Harm::Lose), Just(Harm::Break), (0..2100_usize).prop_map(Harm::Flip)]
}

fn harms() -> impl Strategy<Value = Vec<Harm>> {
    prop::collection::vec(prop_oneof![4 => Just(Harm::None), 1 => harm()], 0..300)
}

fn text(card: &Card) -> String {
    let mut writer = save(card);
    let mut text = Vec::new();
    let mut piece = [0; 64];
    loop {
        match writer.fill(&mut piece) {
            0 => return String::from_utf8(text).expect("a file is text"),
            count => text.extend_from_slice(&piece[..count]),
        }
    }
}

/// The card after it was saved and opened.
fn reopened(card: &Card) -> Card {
    let mut again = Card::new();
    load(text(card).as_bytes(), Protocol::Ultralight, &mut Loading::new(&mut again)).expect("it is ours");
    again
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(400))]

    #[test]
    fn a_tag_is_read_whole_with_its_secret(model in model(), seed in 1..=255_u8, first in 4..44_u8, reads: bool) {
        let mut original = tag(model, seed, Some((first, reads)));
        let mut card = Card::new();
        let secret = secret(&original);
        let ending = read(&mut card, &mut original, secret, |_| Harm::None);
        prop_assert_eq!(ending.result, Ok(()));
        prop_assert_eq!(ending.login, if secret.is_some() { Login::Right } else { Login::NotTried });
        assert_same(&card, &original)?;
    }

    /// Without the secret it reads what is open, and the rest comes with a second reading that has it.
    #[test]
    fn a_reading_goes_on_with_the_secret(model in model(), seed in 1..=255_u8, first in 4..40_u8) {
        let mut original = tag(model, seed, Some((first, true)));
        let Some(secret) = secret(&original) else { return Ok(()) };
        let mut card = Card::new();
        let ending = read(&mut card, &mut original, None, |_| Harm::None);
        prop_assert_eq!(ending, Ending { result: Ok(()), login: Login::NotTried });
        // The password itself is missing too.
        let expected = model.hidden().start.min(first.into());
        prop_assert_eq!(card.missing().next().map(|hole| hole.start), Some(expected));

        let wrong = match secret {
            Secret::Key { random, .. } => Secret::Key { key: [9; 16], random },
            Secret::Password(_) => Secret::Password([9; 4]),
        };
        let ending = read(&mut card, &mut original, Some(wrong), |_| Harm::None);
        prop_assert_eq!(ending, Ending { result: Ok(()), login: Login::Wrong });
        let ending = read(&mut card, &mut original, Some(secret), |_| Harm::None);
        prop_assert_eq!(ending, Ending { result: Ok(()), login: Login::Right });
        assert_same(&card, &original)?;
    }

    /// However bad the air is, no page is ever a wrong one, and what was read is gone on with.
    #[test]
    fn nothing_wrong_is_ever_kept(model in model(), seed in 1..=255_u8, harms in harms()) {
        let mut original = tag(model, seed, None);
        let secret = secret(&original);
        let mut card = Card::new();
        let mut harms = harms.into_iter();
        for _ in 0..200 {
            let ending = read(&mut card, &mut original, secret, |_| harms.next().unwrap_or(Harm::None));
            for at in 0..card.total() {
                prop_assert!(card.page(at).is_none_or(|page| original.page(at) == Some(page)), "page {at}");
            }
            if ending.result == Ok(()) && card.is_whole() {
                break;
            }
        }
        prop_assert!(card.is_whole());
    }

    /// What it says it read is all of it, and the file says the same. The harms are fewer than the times that a question is
    /// asked: nobody can tell a tag that is silent from one of which every answer is lost.
    #[test]
    fn a_loss_is_no_answer(
        model in model(),
        seed in 1..=255_u8,
        harms in prop::collection::vec((0..200_usize, harm()), 0..5),
        leaves in prop::option::of(0..200_usize),
    ) {
        let mut original = tag(model, seed, None);
        let secret = secret(&original);
        let mut card = Card::new();
        let mut at = 0;
        let ending = read(&mut card, &mut original, secret, |_| {
            at += 1;
            if leaves.is_some_and(|leaves| at > leaves) {
                return Harm::Lose;
            }
            harms.iter().find(|(place, _)| *place == at).map_or(Harm::None, |(_, harm)| *harm)
        });
        if ending.result == Ok(()) && ending.login != Login::Unheard {
            assert_same(&card, &original)?;
        }
        if !card.is_empty() {
            prop_assert_eq!(card.model(), model);
            let again = reopened(&card);
            prop_assert_eq!(text(&again), text(&card));
            prop_assert!(again.missing().eq(card.missing()));
        }
    }

    #[test]
    fn a_tag_is_written_and_left_as_the_card(
        model in model(),
        seed in 1..=255_u8,
        first in 4..60_u8,
        reads: bool,
        harms in harms(),
    ) {
        let card = tag(model, seed, None);
        let mut blank = tag(model, seed ^ 0x55, Some((first, reads)));
        let before = blank.clone();
        let secret = secret(&card);
        let mut dialog = Writing::new(&card, secret);
        let mut harms = harms.into_iter();
        let mut is_done = false;
        for _ in 0..200 {
            let mut reader = a::Reader::new(dialog);
            let mut chip = a::Chip::new(blank.identity, Emulated::new(&mut blank, 7));
            let harm = |_: &Frame| harms.next().unwrap_or(Harm::None);
            prop_assert!(meet(&mut reader, &mut field(&mut chip), harm, 20_000));
            is_done = reader.result() == Some(Ok(()));
            dialog = reader.into_dialog();
            if is_done {
                break;
            }
        }
        prop_assert!(is_done);
        // A password that got lost is not sent again: the tag can have a limit.
        let was_lost = dialog.login() == Login::Unheard;
        for at in 0..model.pages() {
            let is_user = model.user_pages().iter().any(|pages| pages.contains(&at));
            let stayed = dialog.stayed().any(|page| page == at);
            prop_assert!(!stayed || was_lost, "page {at}");
            let wanted = if is_user && !stayed { &card } else { &before };
            prop_assert_eq!(blank.page(at), wanted.page(at), "page {}", at);
        }
    }

    /// Whatever a reader sends, the tag neither stops nor lets go of a page behind the password.
    #[test]
    fn a_tag_takes_any_frame(
        model in model(),
        start in any::<u8>(),
        frames in prop::collection::vec((command(), prop::collection::vec(any::<u8>(), 0..20)), 1..60),
    ) {
        let mut original = tag(model, 1, Some((start, true)));
        let mut chip = a::Chip::new(original.identity, Emulated::new(&mut original, 5));
        for (first, rest) in frames {
            let mut frame = Frame::new();
            frame.push(first);
            frame.extend(&rest);
            frame.push_checksum(oxiflipper_nfc::Checksum::A);
            Chip::chosen(&mut chip);
            chip.heard(&frame);
        }
    }
}

fn command() -> impl Strategy<Value = u8> {
    prop_oneof![
        prop::sample::select(vec![0x60, 0x30, 0x3A, 0xA2, 0xA0, 0xA6, 0x3C, 0x39, 0xA5, 0x3E, 0x1B, 0x1A, 0xC2, 0x4B]),
        any::<u8>()
    ]
}

#[test]
fn a_locked_tag_says_which_pages_stayed() {
    let card = tag(Model::Ntag213, 3, None);
    let mut locked = tag(Model::Ntag213, 4, None);
    let [check, inside, ..] = locked.page(2).expect("a page");
    // Pages 5 and 14, and with the late ones 20 and 21.
    locked.set(2, [check, inside, 0x20, 0x40]);
    locked.set(40, [0x04, 0, 0, 0xBD]);
    let mut reader = a::Reader::new(Writing::new(&card, None));
    let mut chip = a::Chip::new(locked.identity, Emulated::new(&mut locked, 7));
    assert!(meet(&mut reader, &mut field(&mut chip), |_| Harm::None, 20_000));
    assert_eq!(reader.result(), Some(Ok(())));
    assert_eq!(reader.dialog().stayed().collect::<Vec<_>>(), [5, 14, 20, 21]);
    assert_eq!(reader.dialog().written(), 32);
}

/// Harms so many of the answers to this command, one after the other.
fn harming(command: u8, harms: &[Harm]) -> impl FnMut(&Frame) -> Harm {
    let (mut is_next, mut harms) = (false, harms.iter());
    move |frame| {
        let is_answer = core::mem::replace(&mut is_next, frame.bytes().first() == Some(&command));
        if is_answer { harms.next().copied().unwrap_or(Harm::None) } else { Harm::None }
    }
}

#[test]
fn noise_and_then_silence_is_no_answer() {
    let mut original = tag(Model::Ntag213, 1, None);
    let mut card = Card::new();
    let harms = [Harm::Break, Harm::Lose, Harm::Lose, Harm::Lose, Harm::Lose];
    let ending = read(&mut card, &mut original, None, harming(0x60, &harms));
    assert_eq!((ending.result, card.is_empty()), (Err(Trouble::Damaged), true));
    let ending = read(&mut card, &mut original, None, harming(0x3C, &harms));
    assert_eq!((ending.result, card.known()), (Err(Trouble::Damaged), 0));
}

#[test]
fn what_a_tag_has_is_asked_as_often_as_its_model() {
    let mut original = tag(Model::Ultralight11, 1, None);
    for command in [0x60, 0x3C, 0x39, 0x3E] {
        let mut card = Card::new();
        let ending = read(&mut card, &mut original, None, harming(command, &[Harm::Lose; 4]));
        assert_eq!(ending.result, Ok(()));
        let theirs = (original.signature, original.counters, original.tearing);
        assert_eq!((card.signature, card.counters, card.tearing), theirs, "{command:02X}");
    }
}

/// Air in which what is asked to find the model is lost, or what is read from page 8 on, or both.
fn losing(model: bool, pages: bool) -> impl FnMut(&Frame) -> Harm {
    move |frame| {
        let is_lost = match *frame.bytes() {
            [0x60 | 0x1A, ..] | [0x30, 41, ..] => model,
            [0x30, page, ..] => pages && page >= 8,
            [0x3A, ..] => pages,
            _ => false,
        };
        if is_lost { Harm::Lose } else { Harm::None }
    }
}

#[test]
fn a_reading_goes_on_when_bad_air_hid_the_model() {
    for model in [Model::Ultralight11, Model::UltralightC, Model::Ntag203, Model::Ntag215] {
        let mut original = tag(model, 1, None);
        let mut card = Card::new();
        let cut = Err(Trouble::Silent);
        assert_eq!(read(&mut card, &mut original, None, losing(true, true)).result, cut, "{model:?}");
        assert_eq!((card.model(), card.known()), (Model::Ultralight, 8), "{model:?}");
        assert_eq!(read(&mut card, &mut original, None, losing(false, true)).result, cut, "{model:?}");
        assert_eq!((card.model(), card.known()), (model, 8), "{model:?}");
        // It is known now, and no silence takes that away.
        assert_eq!(read(&mut card, &mut original, None, losing(true, false)).result, Ok(()), "{model:?}");
        assert_eq!(card.model(), model);
        assert!(card.page(model.user_pages()[0].end - 1).is_some(), "{model:?}");
    }
}

/// A tag that gives a page too many at once.
struct Generous<'a> {
    chip: a::Chip<Emulated<'a>>,
    answer: Frame,
}

impl Chip for Generous<'_> {
    fn heard(&mut self, frame: &Frame) -> Reply<'_> {
        let is_read = frame.bytes().first() == Some(&0x30);
        match self.chip.heard(frame) {
            Reply::Send { frame, after, is_last } if is_read && frame.bytes().len() == 18 => {
                self.answer.clear();
                self.answer.extend(&[7; 20]);
                self.answer.push_checksum(Checksum::A);
                Reply::Send { frame: &self.answer, after, is_last }
            }
            reply => reply,
        }
    }

    fn field_lost(&mut self) {
        self.chip.field_lost();
    }
}

#[test]
fn an_answer_that_is_too_long_is_not_a_password() {
    let mut original = tag(Model::Ultralight, 1, None);
    let mut card = Card::new();
    let chip = a::Chip::new(original.identity, Emulated::new(&mut original, 99));
    let mut chip = Generous { chip, answer: Frame::new() };
    let mut reader = a::Reader::new(Reading::new(&mut card));
    assert!(meet(&mut reader, &mut [(Technology::A, &mut chip)], |_| Harm::None, 20_000));
    assert_eq!((reader.result(), card.known()), (Some(Err(Trouble::Unexpected)), 0));
}

#[test]
fn a_counter_that_nobody_read_is_not_zero_in_the_file() {
    for (model, command) in [(Model::Ultralight11, 0x39), (Model::Ultralight11, 0x3E), (Model::Ntag213, 0x39)] {
        let mut original = tag(model, 1, None);
        let mut card = Card::new();
        read(&mut card, &mut original, None, harming(command, &[Harm::Break; 5]));
        let again = reopened(&card);
        assert_eq!(again.counters[2], card.counters[2]);
        if model == Model::Ultralight11 {
            assert_eq!(again.tearing, card.tearing);
        }
        assert_eq!(text(&again), text(&card));
    }
}

#[test]
fn a_hole_is_where_it_was_after_it_was_saved() {
    let mut original = tag(Model::NtagI2cPlus2k, 1, Some((8, true)));
    let mut card = Card::new();
    assert_eq!(read(&mut card, &mut original, None, |_| Harm::None).result, Ok(()));
    let (first, last) = (card.missing().next().expect("a hole"), card.missing().last().expect("another"));
    assert!(first.end < last.start && last.end == card.total());
    assert_eq!(reopened(&card).missing().collect::<Vec<_>>(), card.missing().collect::<Vec<_>>());
}

#[test]
fn a_yes_with_a_wrong_bit_is_no_refusal() {
    let mut original = tag(Model::NtagI2c1k, 1, None);
    for bit in 0..4 {
        let mut card = Card::new();
        let ending = read(&mut card, &mut original, None, harming(0xC2, &[Harm::Lose, Harm::Flip(bit)]));
        assert_eq!((ending.result, card.is_whole()), (Ok(()), true), "{bit}");
    }
}

#[test]
fn a_password_that_locks_the_tag_is_sent_once() {
    let mut original = tag(Model::Ntag216, 3, Some((4, true)));
    original.set(228, [0x83, 5, 0, 0]);
    let mut card = Card::new();
    let mut sent = 0;
    let mut is_next = false;
    // The tag hears it, and what it says gets lost.
    let ending = read(&mut card, &mut original, Some(Secret::Password([9; 4])), |frame| {
        let was_password = is_next;
        is_next = frame.bytes().first() == Some(&0x1B);
        sent += usize::from(is_next);
        if was_password { Harm::Lose } else { Harm::None }
    });
    assert_eq!((ending, sent, original.failed_logins), (Ending { result: Ok(()), login: Login::Unheard }, 1, 1));
}

#[test]
fn another_tag_is_not_mixed_in() {
    let (mut first, mut second) = (tag(Model::Ntag213, 1, Some((8, true))), tag(Model::Ntag213, 2, None));
    let mut card = Card::new();
    assert_eq!(read(&mut card, &mut first, None, |_| Harm::None).result, Ok(()));
    let before = card.clone();
    assert_eq!(read(&mut card, &mut second, None, |_| Harm::None).result, Err(Trouble::OtherCard));
    assert_eq!(card, before);
}

#[test]
fn a_new_tag_gives_its_password() {
    let mut new = Card::new();
    new.renew(Model::Ntag215, false, [1, 2, 3, 4, 5, 6]);
    let mut card = Card::new();
    assert_eq!(read(&mut card, &mut new, None, |_| Harm::None), Ending { result: Ok(()), login: Login::Right });
    assert!(card.is_whole());
}

#[test]
fn an_ntag_shows_its_number_and_counts() {
    let mut original = tag(Model::Ntag213, 1, None);
    original.set(4, [0; 4]);
    // The number and the counter, from the second byte of page 5 on.
    original.set(41, [0xD0, 0, 5, 0xFF]);
    original.set(42, [0x10, 5, 0, 0]);
    original.counters[2] = Some(0x00AB_CDEF);
    let uid: String = original.identity.uid.bytes().iter().map(|byte| format!("{byte:02X}")).collect();
    let mut card = Card::new();
    read(&mut card, &mut original, None, |_| Harm::None);
    let shown: Vec<u8> = (5..11).filter_map(|at| card.page(at)).flatten().collect();
    assert_eq!(std::str::from_utf8(&shown[1..22]), Ok(format!("{uid}xABCDEF").as_str()));
    // Once for a whole reading, whatever it asked for.
    assert_eq!((card.counters[2], original.counters[2]), (Some(0x00AB_CDF0), Some(0x00AB_CDF0)));
}
