// SPDX-License-Identifier: GPL-3.0-only

//! Our reader and our writer with our own tag, through air that loses and damages what they say. That they agree proves
//! nothing about other tags: `momentum.rs` is for that.

use oxiflipper_nfc::air::{Harm, meet};
use oxiflipper_nfc::blocks::{Answering, Application, Asking, Message, Talk, Work};
use oxiflipper_nfc::file::{load, save};
use oxiflipper_nfc::{Card, Frame, Protocol, Reply, Technology, Trouble, a};
use oxiflipper_type4::{Container, Emulated, Loading, Reading, Stop, Tag, Version, Writing};
use proptest::prelude::*;

/// Lets this talk to a card with that application, and says how it ended.
fn talk<T: Talk>(
    talk: T,
    tag: &(a::Identity, oxiflipper_nfc::blocks::Ats),
    application: impl Application,
    harm: impl FnMut(&Frame) -> Harm,
) -> (Result<(), Trouble>, T) {
    let mut reader = a::Reader::new(Asking::new(talk));
    let mut chip = a::Chip::new(tag.0, Answering::new(tag.1.clone(), application));
    assert!(meet(&mut reader, &mut [(Technology::A, &mut chip)], harm, 50_000), "it never ends");
    (reader.result().expect("it is over"), reader.into_dialog().into_talk())
}

fn harms() -> impl Strategy<Value = Vec<Harm>> {
    let harm = prop_oneof![Just(Harm::Lose), Just(Harm::Break), (0..2100_usize).prop_map(Harm::Flip)];
    prop::collection::vec(prop_oneof![6 => Just(Harm::None), 1 => harm], 0..200)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(300))]

    /// However often the card leaves, what is on it in the end is the message, and in between never a wrong one.
    #[test]
    fn a_message_goes_there_and_back(
        old in prop::collection::vec(any::<u8>(), 0..400),
        new in prop::collection::vec(any::<u8>(), 0..700),
        (most_read, most_written) in (0..400_u16, 0..400_u16),
        harms in harms(),
    ) {
        let mut memory = [0; 1000];
        let mut tag = Tag::new(&mut memory);
        tag.renew([1, 2, 3, 4, 5, 6]);
        tag.container = Some(Container { most_read, most_written, ..Container::DEFAULT });
        tag.write_message(|room| { room[..old.len()].copy_from_slice(&old); old.len() });
        let card = (tag.identity, tag.ats.clone());

        let mut harms = harms.into_iter();
        let mut writing = Writing::new(&new, false);
        for _ in 0..100 {
            let harm = |_: &Frame| harms.next().unwrap_or(Harm::None);
            let (result, then) = talk(writing, &card, Emulated::new(&mut tag), harm);
            writing = then;
            if result == Ok(()) {
                break;
            }
            prop_assert!(tag.message() == old || tag.message() == new || tag.length() == 0);
        }
        prop_assert_eq!(writing.stop(), None);
        prop_assert_eq!(tag.message()[..usize::from(tag.length())].to_vec(), new.clone());
        tag.write_message(|_| new.len());

        // What was read stays, and the next reading goes on with it.
        let mut memory = [0; 1000];
        let mut copy = Tag::new(&mut memory);
        for _ in 0..100 {
            let harm = |_: &Frame| harms.next().unwrap_or(Harm::None);
            let (result, reading) = talk(Reading::new(&mut copy), &card, Emulated::new(&mut tag), harm);
            prop_assert_eq!(reading.stop(), None);
            prop_assert!(new.starts_with(copy.message()));
            if result == Ok(()) {
                break;
            }
        }
        prop_assert!(copy.is_whole());
        prop_assert_eq!(copy.message(), &new[..]);
    }

    /// What is called whole is all that the card has, and a file says as much as the reading did.
    #[test]
    fn a_loss_is_no_answer(
        length in 0..460_usize,
        is_chip: bool,
        reading in prop::sample::select(vec![0, 0, 0, 0x80]),
        harms in prop::collection::vec((0..60_usize, prop::sample::select(vec![Harm::Lose, Harm::Break])), 0..6),
        leaves in prop::option::of(0..60_usize),
    ) {
        const ROOM: usize = 400;
        let message: Vec<u8> = (0..length).map(|at| at as u8).collect();
        let mut memory = [0; 500];
        let mut tag = Tag::new(&mut memory);
        tag.renew([1, 2, 3, 4, 5, 6]);
        tag.write_message(|room| { room[..length].copy_from_slice(&message); length });
        tag.container = Some(Container { reading, ..Container::DEFAULT });
        let card = (tag.identity, tag.ats.clone());

        let mut memory = [0; ROOM];
        let mut copy = Tag::new(&mut memory);
        let mut at = 0;
        let harm = |_: &Frame| {
            at += 1;
            if leaves.is_some_and(|leaves| at > leaves) {
                return Harm::Lose;
            }
            harms.iter().find(|(place, _)| *place == at).map_or(Harm::None, |(_, harm)| *harm)
        };
        let version = is_chip.then_some(VERSION);
        let (result, _) = talk(Reading::new(&mut copy), &card, Chip { tag: Emulated::new(&mut tag), version, sent: 0 }, harm);
        let is_readable = reading == 0 && length <= ROOM;
        prop_assert!(message.starts_with(copy.message()));
        prop_assert!(!copy.is_whole() || is_readable && copy.message() == message);
        prop_assert!(!copy.is_whole() || copy.version == version.map(Version));
        prop_assert!(result != Ok(()) || copy.is_whole() == is_readable, "{result:?}");

        let mut memory = [0; ROOM];
        let mut again = Tag::new(&mut memory);
        let protocol = oxiflipper_nfc::file::Stored::protocol(&copy);
        load(text(&copy).as_bytes(), protocol, &mut Loading::new(&mut again)).expect("it is ours");
        if protocol == Protocol::Type4 {
            prop_assert_eq!(again.is_whole(), copy.is_whole());
        }
        prop_assert_eq!((again.message(), again.length()), (copy.message(), copy.length()));
        prop_assert_eq!((again.container, again.version), (copy.container, copy.version));
    }

    /// Whatever a card answers, the reader and the writer come to an end.
    #[test]
    fn any_card_is_survived(answers in prop::collection::vec(answer(), 1..40), message in prop::collection::vec(any::<u8>(), 0..300)) {
        let mut memory = [0; 100];
        let mut tag = Tag::new(&mut memory);
        tag.renew([0; 6]);
        let card = (tag.identity, tag.ats.clone());
        tag.clear();
        let _ = talk(Reading::new(&mut tag), &card, Saying(answers.iter().cycle()), |_| Harm::None);
        prop_assert!(tag.message().len() <= 100);
        let _ = talk(Writing::new(&message, true), &card, Saying(answers.iter().cycle()), |_| Harm::None);
    }

    #[test]
    fn a_tag_takes_any_command(commands in prop::collection::vec(command(), 1..40), partly: bool) {
        let mut memory = [0; 100];
        let mut tag = Tag::new(&mut memory);
        tag.renew([0; 6]);
        tag.write_message(|_| if partly { 0 } else { 60 });
        let mut card = Emulated::new(&mut tag);
        for command in commands {
            let mut answer = Message::new();
            prop_assert_eq!(card.command(&command, &mut answer), Work::Done);
            prop_assert!(!answer.is_cut() && answer.len() >= 2);
        }
    }
}

/// It starts as one of an NTAG 424 does.
const VERSION: [u8; 29] =
    [4, 4, 2, 0x30, 0, 17, 5, 4, 4, 2, 1, 2, 17, 5, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15];

/// A tag that also says which chip it is, when it has something to say. The other kind does not know the question, and
/// refuses it.
struct Chip<'r, 'a> {
    tag: Emulated<'r, 'a>,
    version: Option<[u8; 29]>,
    sent: usize,
}

impl Application for Chip<'_, '_> {
    fn chosen(&mut self) {
        self.tag.chosen();
    }

    fn command(&mut self, command: &[u8], answer: &mut Message) -> Work {
        let (Some(version), [0x90, code @ (0x60 | 0xAF), ..]) = (self.version, command) else {
            return self.tag.command(command, answer);
        };
        let start = if *code == 0x60 { 0 } else { self.sent };
        self.sent = if start == 14 { 29 } else { start + 7 };
        answer.extend(&version[start..self.sent]);
        answer.extend(&[0x91, if self.sent == 29 { 0 } else { 0xAF }]);
        Work::Done
    }

    fn resume(&mut self, answer: &mut Message) -> Work {
        self.tag.resume(answer)
    }
}

/// The first one is taken away after that many frames, and the other one is there as soon as the field was off.
struct Phones<C> {
    all: [C; 2],
    left: usize,
}

impl<C: Card> Card for Phones<C> {
    fn heard(&mut self, frame: &Frame) -> Reply<'_> {
        if self.left == 0 {
            return self.all[1].heard(frame);
        }
        self.left -= 1;
        self.all[0].heard(frame)
    }

    fn field_lost(&mut self) {
        self.all.iter_mut().for_each(Card::field_lost);
    }
}

fn text(tag: &Tag<'_>) -> String {
    let mut writer = save(tag);
    let mut text = Vec::new();
    let mut piece = [0; 64];
    loop {
        match writer.fill(&mut piece) {
            0 => return String::from_utf8(text).expect("a file is text"),
            count => text.extend_from_slice(&piece[..count]),
        }
    }
}

fn answer() -> impl Strategy<Value = Vec<u8>> {
    let container = (any::<[u8; 4]>(), any::<u16>()).prop_map(|(most, size)| {
        let [high, low] = size.to_be_bytes();
        [&[0, 15, 0x20][..], &most, &[4, 6, 0xE1, 4, high, low, 0, 0]].concat()
    });
    let data = prop_oneof![
        3 => Just(Vec::new()),
        1 => prop::collection::vec(any::<u8>(), 0..260),
        2 => container,
    ];
    let status = prop::sample::select(vec![[0x90, 0], [0x90, 0], [0x90, 0], [0x91, 0], [0x91, 0xAF], [0x6A, 0x82]]);
    (data, status).prop_map(|(data, status)| [&data[..], &status].concat())
}

fn command() -> impl Strategy<Value = Vec<u8>> {
    prop_oneof![
        Just(vec![0, 0xA4, 4, 0, 7, 0xD2, 0x76, 0, 0, 0x85, 1, 1]),
        Just(vec![0, 0xA4, 0, 0x0C, 2, 0xE1, 3]),
        Just(vec![0, 0xA4, 0, 0x0C, 2, 0xE1, 4]),
        (0..110_u8, any::<u8>()).prop_map(|(start, most)| vec![0, 0xB0, 0, start, most]),
        (0..110_u8, any::<u16>()).prop_map(|(start, most)| [&[0, 0xB0, 0, start, 0][..], &most.to_be_bytes()].concat()),
        (0..110_u8, prop::collection::vec(any::<u8>(), 1..100)).prop_map(|(start, data)| [
            &[0, 0xD6, 0, start, data.len() as u8][..],
            &data
        ]
        .concat()),
        prop::collection::vec(any::<u8>(), 0..20),
    ]
}

/// Answers with one of these after the other, whatever it is asked.
struct Saying<'a, I: Iterator<Item = &'a Vec<u8>>>(I);

impl<'a, I: Iterator<Item = &'a Vec<u8>>> Application for Saying<'a, I> {
    fn chosen(&mut self) {}

    fn command(&mut self, _: &[u8], answer: &mut Message) -> Work {
        answer.extend(self.0.next().expect("it goes round"));
        Work::Done
    }

    fn resume(&mut self, _: &mut Message) -> Work {
        Work::Silence
    }
}

#[test]
fn locks_hold_and_are_told() {
    let mut memory = [0; 100];
    let mut tag = Tag::new(&mut memory);
    tag.renew([1; 6]);
    tag.write_message(|_| 10);
    let card = (tag.identity, tag.ats.clone());
    let open = Container::DEFAULT;

    tag.container = Some(Container { writing: 0xFF, ..open });
    let (result, writing) = talk(Writing::new(&[1, 2, 3], false), &card, Emulated::new(&mut tag), |_| Harm::None);
    assert_eq!((result, writing.stop()), (Ok(()), Some(Stop::Locked)));

    tag.container = Some(Container { reading: 0x80, ..open });
    let mut memory = [0; 100];
    let mut copy = Tag::new(&mut memory);
    let (result, reading) = talk(Reading::new(&mut copy), &card, Emulated::new(&mut tag), |_| Harm::None);
    assert_eq!((result, reading.stop()), (Ok(()), Some(Stop::Locked)));

    tag.container = Some(open);
    let (result, writing) = talk(Writing::new(&[1; 101], false), &card, Emulated::new(&mut tag), |_| Harm::None);
    assert_eq!((result, writing.stop()), (Ok(()), Some(Stop::TooLong)));
}

/// Both make up a new number each time that they get a field, so nothing but the number tells them apart.
#[test]
fn two_phones_never_become_one() {
    for moves in 0..60 {
        let lengths = [700, 300];
        let (mut first, mut second) = ([1; 700], [2; 700]);
        let (mut first, mut second) = (Tag::new(&mut first), Tag::new(&mut second));
        first.renew([0; 6]);
        second.renew([0; 6]);
        first.write_message(|_| lengths[0]);
        second.write_message(|_| lengths[1]);
        let ats = first.ats.clone();
        let number = |last| a::Identity { uid: a::Uid::Four([8, 0, 0, last]), atqa: [0, 4], sak: 0x20 };
        let mut phones = Phones {
            all: [
                a::Chip::new(number(1), Answering::new(ats.clone(), Emulated::new(&mut first))),
                a::Chip::new(number(2), Answering::new(ats, Emulated::new(&mut second))),
            ],
            left: moves,
        };
        let mut memory = [0; 700];
        let mut copy = Tag::new(&mut memory);
        let mut reader = a::Reader::new(Asking::new(Reading::new(&mut copy)));
        assert!(meet(&mut reader, &mut [(Technology::A, &mut phones)], |_| Harm::None, 50_000));
        assert_eq!(reader.result(), Some(Ok(())));
        let whose = copy.identity.uid.bytes()[3];
        assert!(
            copy.is_whole() && copy.message() == vec![whose; lengths[usize::from(whose) - 1]],
            "after {moves} frames"
        );
    }
}

#[test]
fn a_tag_that_left_too_soon_is_not_an_empty_one() {
    let mut memory = [7; 100];
    let mut tag = Tag::new(&mut memory);
    tag.renew([1; 6]);
    tag.write_message(|_| 100);
    let card = (tag.identity, tag.ats.clone());
    for leaves in 0..60 {
        let mut memory = [0; 100];
        let mut copy = Tag::new(&mut memory);
        let mut at = 0;
        let harm = |_: &Frame| {
            at += 1;
            if at > leaves { Harm::Lose } else { Harm::None }
        };
        let _ = talk(Reading::new(&mut copy), &card, Emulated::new(&mut tag), harm);
        let mut memory = [0; 100];
        let mut again = Tag::new(&mut memory);
        load(text(&copy).as_bytes(), Protocol::Type4, &mut Loading::new(&mut again)).expect("it is ours");
        for tag in [copy, again] {
            assert_eq!(tag.is_whole(), tag.message().len() == 100, "after {leaves} frames");
        }
    }
}

#[test]
fn a_chip_that_answers_in_noise_is_no_other_chip() {
    let mut memory = [0; 100];
    let mut tag = Tag::new(&mut memory);
    tag.renew([1; 6]);
    let card = (tag.identity, tag.ats.clone());
    let mut memory = [0; 100];
    let mut copy = Tag::new(&mut memory);
    // Twice as often as a block is asked for.
    let mut broken = 0;
    let harm = |frame: &Frame| {
        let is_version = frame.bytes().windows(3).any(|bytes| bytes == [5, 0x91, 0xAF]);
        if is_version && broken < 8 {
            broken += 1;
            return Harm::Break;
        }
        Harm::None
    };
    let chip = Chip { tag: Emulated::new(&mut tag), version: Some(VERSION), sent: 0 };
    let (result, _) = talk(Reading::new(&mut copy), &card, chip, harm);
    assert_eq!((result, copy.version), (Ok(()), Some(Version(VERSION))));
}
