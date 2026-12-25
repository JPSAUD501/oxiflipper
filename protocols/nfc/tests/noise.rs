// SPDX-License-Identifier: GPL-3.0-only

//! Our reader and our card with each other, through air that loses and damages what they say. That they agree proves
//! nothing about other cards: `momentum.rs` is for that.

use oxiflipper_nfc::air::{Habits, Harm, Turns, meet};
use oxiflipper_nfc::apdu::{Command, Status, answer};
use oxiflipper_nfc::blocks::{Answering, Application, Asking, Ats, Introduced, Message, Next, Talk, Work};
use oxiflipper_nfc::{
    Ask, Card, Choosing, Chosen, Cycles, Dialog, Frame, Question, Reaction, Reader, Reply, Seen, Session, Step, Tag,
    Technology, Told, Trouble, a, b,
};
use proptest::prelude::*;

const NUMBER: a::Identity = a::Identity { uid: a::Uid::Seven([4, 1, 2, 3, 4, 5, 6]), atqa: [0x03, 0x44], sak: 0x20 };
const NUMBER_B: b::Identity = b::Identity { uid: [1, 2, 3, 4], application: [5, 6, 7, 8], protocol: [0, 0x81, 0x71] };

/// Asks each of these, and stops at the first trouble.
#[derive(Default)]
struct Asker {
    commands: Vec<Vec<u8>>,
    answers: Vec<Vec<u8>>,
    trouble: Option<Trouble>,
}

impl Talk for Asker {
    fn chosen(&mut self, _: Introduced<'_>) {}

    fn ask(&mut self, command: &mut Message) -> Next {
        match (self.trouble, self.commands.get(self.answers.len())) {
            (Some(trouble), _) => Next::Fail(trouble),
            (None, Some(next)) => {
                command.extend(next);
                Next::Send
            }
            (None, None) => Next::Over,
        }
    }

    fn told(&mut self, answer: Result<&[u8], Trouble>) {
        match answer {
            Ok(answer) => self.answers.push(answer.to_vec()),
            Err(trouble) => self.trouble = Some(trouble),
        }
    }
}

/// Turns every command around, and needs time for one that starts with an odd byte.
#[derive(Default)]
struct Turning {
    heard: Vec<Vec<u8>>,
}

impl Application for Turning {
    fn chosen(&mut self) {}

    fn command(&mut self, command: &[u8], answer: &mut Message) -> Work {
        self.heard.push(command.to_vec());
        if command.first().is_some_and(|first| first % 2 == 1) { Work::Later(3) } else { self.resume(answer) }
    }

    fn resume(&mut self, answer: &mut Message) -> Work {
        answer.extend(&turned(self.heard.last().expect("a command came")));
        Work::Done
    }
}

fn turned(bytes: &[u8]) -> Vec<u8> {
    bytes.iter().rev().copied().collect()
}

fn harm() -> impl Strategy<Value = Harm> {
    prop_oneof![Just(Harm::Lose), Just(Harm::Break), (0..2100_usize).prop_map(Harm::Flip)]
}

fn ats(code: u8) -> Ats {
    // From 16 to 256 bytes in a frame, and the shortest wait.
    Ats::new(&[5, 0x70 | code, 0x80, 0x00, 0x00]).expect("a right one")
}

fn commands() -> impl Strategy<Value = Vec<Vec<u8>>> {
    prop::collection::vec(prop::collection::vec(any::<u8>(), 1..=264), 1..5)
}

/// How it ended, and what each side heard.
type Ending = (Result<(), Trouble>, Vec<Vec<u8>>, Vec<Vec<u8>>);

fn talk(is_a: bool, code: u8, commands: &[Vec<u8>], harms: impl FnMut(&Frame) -> Harm) -> Ending {
    let asker = Asking::new(Asker { commands: commands.to_vec(), ..Asker::default() });
    if is_a {
        let mut reader = a::Reader::new(asker);
        let mut card = a::Chip::new(NUMBER, Answering::new(ats(code), Turning::default()));
        assert!(meet(&mut reader, &mut [(Technology::A, &mut card)], harms, 5000));
        let result = reader.result().expect("it is over");
        (result, reader.into_dialog().into_talk().answers, card.tag().application().heard.clone())
    } else {
        let mut reader = b::Reader::new(asker);
        let identity = b::Identity { protocol: [0, code << 4 | 1, 0], ..NUMBER_B };
        let mut card = b::Chip::new(identity, Answering::new(Ats::default(), Turning::default()));
        assert!(meet(&mut reader, &mut [(Technology::B, &mut card)], harms, 5000));
        let result = reader.result().expect("it is over");
        (result, reader.into_dialog().into_talk().answers, card.tag().application().heard.clone())
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(2000))]

    /// However bad the air is, no answer is ever a wrong one and no command is ever carried out twice.
    #[test]
    fn nothing_wrong_is_ever_believed(
        is_a: bool,
        code in 0..=8_u8,
        commands in commands(),
        harms in prop::collection::vec(prop_oneof![2 => Just(Harm::None), 1 => harm()], 0..200),
    ) {
        let mut harms = harms.into_iter();
        let (result, answers, heard) = talk(is_a, code, &commands, |_| harms.next().unwrap_or(Harm::None));
        prop_assert!(result != Ok(()) || answers.len() == commands.len());
        for (command, answer) in commands.iter().zip(&answers) {
            prop_assert_eq!(&turned(command), answer);
        }
        prop_assert!(commands.starts_with(&heard), "{} commands were carried out {} times", commands.len(), heard.len());
    }

    /// When only some of it is lost, all of it comes through.
    #[test]
    fn a_card_that_is_held_badly_is_read(
        is_a: bool,
        code in 0..=8_u8,
        commands in commands(),
        start in 0..20_usize,
        harms in prop::collection::vec((20..60_usize, harm()), 0..20),
    ) {
        // Which frame gets which harm. Choosing a card takes 14 frames, and one that is lost there starts it over.
        let mut at = start;
        let harms: Vec<(usize, Harm)> = harms.into_iter().map(|(after, harm)| { at += after; (at, harm) }).collect();
        let mut count = 0;
        let (result, answers, _) = talk(is_a, code, &commands, |_| {
            count += 1;
            harms.iter().find(|(at, _)| *at == count).map_or(Harm::None, |(_, harm)| *harm)
        });
        prop_assert_eq!(result, Ok(()));
        prop_assert_eq!(answers.len(), commands.len());
    }

    /// Whatever is in the field, a card neither stops nor says anything longer than a frame.
    #[test]
    fn a_card_takes_any_frame(frames in prop::collection::vec(prop::collection::vec(any::<u8>(), 0..64), 1..40)) {
        let mut card = a::Chip::new(NUMBER, Answering::new(ats(8), Turning::default()));
        let mut card_b = b::Chip::new(NUMBER_B, Answering::new(Ats::default(), Turning::default()));
        for bytes in [&[0x52][..], &[0xE0, 0x80]].into_iter().chain(frames.iter().map(Vec::as_slice)) {
            for checksum in [oxiflipper_nfc::Checksum::A, oxiflipper_nfc::Checksum::B] {
                let mut frame = Frame::new();
                frame.extend(bytes);
                frame.push_checksum(checksum);
                card.heard(&frame);
                card_b.heard(&frame);
            }
        }
        card.chosen();
    }

    /// Several cards at once: the reader ends with one of them, whole, and knows that there are others.
    #[test]
    fn one_card_is_found_among_several(uids in prop::collection::hash_set(uid(), 1..5), sak in any::<u8>()) {
        let uids: Vec<a::Uid> = uids.into_iter().collect();
        let mut cards: Vec<_> = uids
            .iter()
            .map(|uid| a::Chip::new(a::Identity { uid: *uid, atqa: [0, 0x04], sak: sak & !0x04 }, ()))
            .collect();
        let mut field: Vec<_> = cards.iter_mut().map(|card| (Technology::A, card as &mut dyn Card)).collect();
        let mut reader = a::Reader::new(());
        prop_assert!(meet(&mut reader, &mut field, |_| Harm::None, 1000));
        prop_assert_eq!(reader.result(), Some(Ok(())));
        let found = reader.identity().expect("it was found").uid;
        prop_assert!(uids.contains(&found));
        prop_assert_eq!(reader.is_crowded(), uids.len() > 1);
    }
}

fn uid() -> impl Strategy<Value = a::Uid> {
    // Not all numbers are possible: 88 means that there is more, and starts none.
    let first = (0..0x88_u8).prop_map(|byte| byte & 0x13);
    (first, any::<[u8; 9]>(), 0..3).prop_map(|(first, rest, length)| {
        let bytes = [&[first][..], &rest.map(|byte| byte & 0x81)].concat();
        a::Uid::new(&bytes[..[4, 7, 10][length as usize]]).expect("a length that there is")
    })
}

#[test]
fn cards_of_type_b_take_turns() {
    for last in 0..=255 {
        let mut first = b::Chip::new(NUMBER_B, ());
        let mut second = b::Chip::new(b::Identity { uid: [9, 9, 9, last], ..NUMBER_B }, ());
        let mut reader = b::Reader::new(());
        let field: &mut [(_, &mut dyn Card)] = &mut [(Technology::B, &mut first), (Technology::B, &mut second)];
        assert!(meet(&mut reader, field, |_| Harm::None, 1000));
        assert_eq!(reader.result(), Some(Ok(())), "{last}");
    }
}

/// Reads, wakes the card up in some way, and reads again, until the card was woken that many times.
struct Waking {
    turns_off: bool,
    times: usize,
    steps: usize,
    chosen: usize,
    trouble: Option<Trouble>,
}

impl Waking {
    fn new(turns_off: bool, times: usize) -> Self {
        Self { turns_off, times, steps: 0, chosen: 0, trouble: None }
    }
}

impl Talk for Waking {
    fn chosen(&mut self, _: Introduced<'_>) {
        self.chosen += 1;
    }

    fn ask(&mut self, command: &mut Message) -> Next {
        self.steps += 1;
        if let Some(trouble) = self.trouble {
            Next::Fail(trouble)
        } else if self.steps > 2 * self.times + 1 {
            Next::Over
        } else if self.steps.is_multiple_of(2) {
            Next::Wake { turns_off: self.turns_off }
        } else {
            command.push(0);
            Next::Send
        }
    }

    fn told(&mut self, answer: Result<&[u8], Trouble>) {
        match answer {
            Ok(answer) => assert_eq!(answer, [0]),
            Err(trouble) => self.trouble = Some(trouble),
        }
    }
}

/// Reads one card, and has another one there when it wakes it.
fn notices_another<C: Choosing>(card: &mut dyn Card, other: &mut dyn Card)
where
    Asking<Waking>: Dialog<C::Identity>,
{
    for turns_off in [false, true] {
        let mut reader = Session::<C, _>::new(Asking::new(Waking::new(turns_off, 1)));
        assert!(meet(&mut reader, &mut [(C::TECHNOLOGY, &mut *card)], |_| Harm::None, 100));
        assert_eq!((reader.result(), reader.dialog().talk().chosen), (Some(Ok(())), 2));

        let mut reader = Session::<C, _>::new(Asking::new(Waking::new(turns_off, 1)));
        while reader.dialog().talk().steps < 2 {
            assert!(!meet(&mut reader, &mut [(C::TECHNOLOGY, &mut *card)], |_| Harm::None, 1));
        }
        assert!(meet(&mut reader, &mut [(C::TECHNOLOGY, &mut *other)], |_| Harm::None, 100));
        assert_eq!(reader.result(), Some(Err(Trouble::OtherCard)));
    }
}

#[test]
fn a_card_that_was_changed_is_noticed() {
    notices_another::<a::Choosing>(&mut card_with(NUMBER.uid), &mut card_with(a::Uid::Four([1, 2, 3, 4])));
    let mut other = card_b_with(b::Identity { uid: [9; 4], application: [9; 4], ..NUMBER_B });
    notices_another::<b::Choosing>(&mut card_b_with(NUMBER_B), &mut other);
}

/// Wakes the card again and again and says nothing to it, as whoever tries one key after the other.
struct Knocking {
    turns_off: bool,
    left: usize,
}

impl<I> Dialog<I> for Knocking {
    fn chosen(&mut self, _: &I) {
        self.left -= 1;
    }

    fn ask(&mut self, _: &mut Frame) -> Ask {
        if self.left > 0 { Ask::Wake { turns_off: self.turns_off } } else { Ask::Over }
    }

    fn told(&mut self, _: Told<'_>) {}
}

/// Asks the same until it was answered that many times, and wakes the card when it was not.
struct Insisting {
    turns_off: bool,
    left: usize,
    is_heard: bool,
}

impl<I> Dialog<I> for Insisting {
    fn chosen(&mut self, _: &I) {
        self.is_heard = true;
    }

    fn ask(&mut self, question: &mut Frame) -> Ask {
        if self.left == 0 {
            return Ask::Over;
        }
        if !self.is_heard {
            return Ask::Wake { turns_off: self.turns_off };
        }
        question.extend(&[0x30, 0x00]);
        Ask::Send(Question::new(Cycles(5000)))
    }

    fn told(&mut self, told: Told<'_>) {
        self.is_heard = matches!(told, Told::Checked([0x30, 0x00]));
        self.left -= usize::from(self.is_heard);
    }
}

/// Says whatever it hears.
struct Echo;

impl Tag for Echo {
    fn chosen(&mut self, _: Chosen) {}

    fn told(&mut self, told: Told<'_>, answer: &mut Frame) -> Reaction {
        let Told::Checked(bytes) = told else { return Reaction::Silence };
        answer.extend(bytes);
        Reaction::ANSWER
    }
}

/// How a reading of several cards ended.
#[derive(Debug)]
struct Outcome {
    result: Result<(), Trouble>,
    /// Whether the card at the end is the one that was chosen first.
    is_same: bool,
    frames: usize,
}

/// `renews` says whether a card makes up new numbers. Any other has to have the same one at the end. `harm` gets the number
/// of the frame. The late cards come when the first one was chosen.
fn read<C: Choosing, D: Dialog<C::Identity>>(
    renews: impl Fn(&C::Identity) -> bool,
    dialog: D,
    mut cards: Vec<Box<dyn Card>>,
    mut late: Vec<Box<dyn Card>>,
    mut harm: impl FnMut(usize) -> Harm,
) -> Outcome {
    let mut reader = Session::<C, D>::new(dialog);
    let mut frames = 0;
    let mut first = None;
    loop {
        let mut field: Vec<(_, &mut dyn Card)> = Vec::new();
        for card in &mut cards {
            field.push((C::TECHNOLOGY, card.as_mut()));
        }
        let harm = |_: &Frame| {
            frames += 1;
            harm(frames)
        };
        if meet(&mut reader, &mut field, harm, 1) {
            break;
        }
        if first.is_none() && reader.identity().is_some() {
            first = reader.identity().cloned();
            cards.append(&mut late);
        }
    }
    let is_same = first.zip(reader.identity()).is_some_and(|(first, last)| C::is_same(&first, last, renews(&first)));
    Outcome { result: reader.result().expect("it is over"), is_same, frames }
}

/// Loses and breaks each frame of a conversation, one at a time. All of them have to end well, and with the card that was
/// chosen first.
fn survives_each_lost_frame<C: Choosing, D: Dialog<C::Identity>>(
    renews: bool,
    dialog: impl Fn() -> D,
    cards: impl Fn() -> Vec<Box<dyn Card>>,
) {
    let talk = |harmed: Option<(usize, Harm)>| {
        let harm = |frame| harmed.filter(|(at, _)| *at == frame).map_or(Harm::None, |(_, harm)| harm);
        let outcome = read::<C, D>(|_| renews, dialog(), cards(), Vec::new(), harm);
        let is_right = outcome.result == Ok(()) && outcome.is_same;
        assert!(is_right, "{} cards of {:?}, {harmed:?}: {outcome:?}", cards().len(), C::TECHNOLOGY);
        outcome.frames
    };
    let frames = talk(None);
    for at in 1..=frames {
        talk(Some((at, Harm::Lose)));
        talk(Some((at, Harm::Break)));
    }
}

/// As many cards as somebody can have in a wallet, that differ in nothing but their number.
const NUMBERS: [a::Uid; 3] = [NUMBER.uid, a::Uid::Four([9, 2, 3, 4]), a::Uid::Seven([4, 1, 2, 3, 4, 5, 7])];
const NUMBERS_B: [[u8; 4]; 3] = [NUMBER_B.uid, [1, 2, 3, 5], [9, 9, 9, 9]];

fn cards_a<T: Tag + 'static>(many: usize, tag: impl Fn() -> T) -> Vec<Box<dyn Card>> {
    let card = |uid: &a::Uid| Box::new(a::Chip::new(a::Identity { uid: *uid, ..NUMBER }, tag())) as Box<dyn Card>;
    NUMBERS[..many].iter().map(card).collect()
}

fn cards_b<T: Tag + 'static>(many: usize, tag: impl Fn() -> T) -> Vec<Box<dyn Card>> {
    let card = |uid: &[u8; 4]| Box::new(b::Chip::new(b::Identity { uid: *uid, ..NUMBER_B }, tag())) as Box<dyn Card>;
    NUMBERS_B[..many].iter().map(card).collect()
}

#[test]
fn one_lost_frame_never_ends_a_reading() {
    for (many, turns_off) in (1..=NUMBERS.len()).flat_map(|many| [(many, false), (many, true)]) {
        let knocking = || Knocking { turns_off, left: 5 };
        survives_each_lost_frame::<a::Choosing, _>(false, knocking, || cards_a(many, || ()));
        survives_each_lost_frame::<b::Choosing, _>(false, knocking, || cards_b(many, || ()));
        let insisting = || Insisting { turns_off, left: 5, is_heard: true };
        survives_each_lost_frame::<a::Choosing, _>(false, insisting, || cards_a(many, || Echo));
        survives_each_lost_frame::<b::Choosing, _>(false, insisting, || cards_b(many, || Echo));
        let waking = || Asking::new(Waking::new(turns_off, 5));
        let turning = |ats: Ats| move || Answering::new(ats.clone(), Turning::default());
        survives_each_lost_frame::<a::Choosing, _>(false, waking, || cards_a(many, turning(ats(8))));
        survives_each_lost_frame::<b::Choosing, _>(false, waking, || cards_b(many, turning(Ats::default())));
    }
}

#[test]
fn a_card_that_is_taken_away_is_gone() {
    for turns_off in [false, true] {
        let mut reader = a::Reader::new(Knocking { turns_off, left: 5 });
        let mut card = a::Chip::new(NUMBER, ());
        while reader.dialog().left > 2 {
            meet(&mut reader, &mut [(Technology::A, &mut card)], |_| Harm::None, 1);
        }
        assert!(meet(&mut reader, &mut [], |_| Harm::None, 20));
        assert_eq!(reader.result(), Some(Err(Trouble::Gone)));
    }
}

fn card_with(uid: a::Uid) -> a::Chip<Answering<Turning>> {
    a::Chip::new(a::Identity { uid, ..NUMBER }, Answering::new(ats(8), Turning::default()))
}

fn card_b_with(identity: b::Identity) -> b::Chip<Answering<Turning>> {
    b::Chip::new(identity, Answering::new(Ats::default(), Turning::default()))
}

/// Makes up another number from time to time.
struct Renewing {
    card: Box<dyn Card>,
    make: Box<dyn Fn(u32) -> Box<dyn Card>>,
    times: u32,
    number: Number,
    is_asleep: bool,
}

impl Renewing {
    fn boxed(number: Number, make: impl Fn(u32) -> Box<dyn Card> + 'static) -> Box<dyn Card> {
        Box::new(Self { card: make(0), make: Box::new(make), times: 0, number, is_asleep: false })
    }

    fn renew(&mut self, times: u32) {
        self.times = times;
        self.card = (self.make)(times);
        self.is_asleep = false;
    }
}

impl Card for Renewing {
    fn heard(&mut self, frame: &Frame) -> Reply<'_> {
        let is_woken = self.is_asleep && matches!(*frame.bytes(), [0x05, _, 0x08, _, _]);
        if is_woken && matches!(self.number, Number::RenewsWhenWoken | Number::RenewsOnlyWhenWoken) {
            self.renew(self.times + 1);
        }
        let reply = self.card.heard(frame);
        self.is_asleep |= matches!(reply, Reply::Sleep | Reply::Send { is_last: true, .. });
        reply
    }

    fn field_lost(&mut self) {
        self.renew(if self.number == Number::RenewsOnlyWhenWoken { 0 } else { self.times + 1 });
    }
}

/// A phone has another number each time, and is the same one all the same, also next to a card of another kind.
#[test]
fn a_number_that_is_made_up_can_change() {
    let phone = || Renewing::boxed(Number::Renews, |times| Box::new(card_with(a::Uid::Four([8, 1, 2, times as u8]))));
    for turns_off in [false, true] {
        let waking = || Asking::new(Waking::new(turns_off, 5));
        survives_each_lost_frame::<a::Choosing, _>(true, waking, || vec![phone()]);
        survives_each_lost_frame::<a::Choosing, _>(true, waking, || vec![phone(), Box::new(card_with(NUMBER.uid))]);
    }
}

/// What the number of a card does.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Number {
    Stays,
    /// It is a new one with each field.
    Renews,
    /// And also each time that the card wakes. In type B, the standard had it so in 2001.
    RenewsWhenWoken,
    /// It is the first one again with each field.
    RenewsOnlyWhenWoken,
}

const TURNS: [Turns; 3] = [Turns::Any, Turns::First, Turns::None];
const CHANGES: [Number; 3] = [Number::Stays, Number::Renews, Number::RenewsWhenWoken];

/// A card of one of the kinds that the standard has. Those with the same application are of one kind for a reader.
fn kind_of_b(turns: Turns, number: Number, application: u8, seed: u32) -> Box<dyn Card> {
    let make = move |times: u32| {
        let number = (seed << 16 | u32::from(application) << 8 | times).wrapping_mul(0x9E37_79B9);
        let identity = b::Identity { uid: number.to_be_bytes(), application: [application; 4], ..NUMBER_B };
        Box::new(Habits::new(card_b_with(identity), turns, seed % 2 == 1)) as Box<dyn Card>
    };
    match number {
        Number::Stays => make(0),
        _ => Renewing::boxed(number, make),
    }
}

#[test]
fn every_kind_of_type_b_is_read_alone() {
    let only_when_woken = [false, true].map(|turns_off| (Turns::Any, Number::RenewsOnlyWhenWoken, turns_off));
    for (turns, number, turns_off) in kinds().chain(only_when_woken) {
        for seed in 0..20 {
            let waking = || Asking::new(Waking::new(turns_off, 3));
            let renews = number != Number::Stays;
            let card = || vec![kind_of_b(turns, number, 5, seed)];
            survives_each_lost_frame::<b::Choosing, _>(renews, waking, card);
        }
    }
}

/// Next to any other card. Two that take no turns are left out: no reader can choose one of them.
#[test]
fn every_kind_of_type_b_is_read_next_to_another() {
    for (turns, number, turns_off) in kinds() {
        for other in TURNS.into_iter().filter(|other| (turns, *other) != (Turns::None, Turns::None)) {
            // One that has a new number is only told from another card when that is of another kind.
            for application in if number == Number::Stays { &[5, 9][..] } else { &[9] } {
                for seed in 0..5 {
                    let waking = || Asking::new(Waking::new(turns_off, 3));
                    let cards = || {
                        let other = kind_of_b(other, Number::Stays, *application, seed + 100);
                        vec![kind_of_b(turns, number, 5, seed), other]
                    };
                    survives_each_lost_frame::<b::Choosing, _>(number != Number::Stays, waking, cards);
                }
            }
        }
    }
}

/// Two that take no turns and differ only in their number. The reader knows the one that was there first.
#[test]
fn a_known_number_needs_no_turns() {
    for (seed, turns_off) in (0..50).flat_map(|seed| [(seed, false), (seed, true)]) {
        let card = |seed| vec![kind_of_b(Turns::None, Number::Stays, 5, seed)];
        let dialog = Asking::new(Waking::new(turns_off, 3));
        let outcome = read::<b::Choosing, _>(|_| false, dialog, card(seed), card(seed + 100), |_| Harm::None);
        assert!(outcome.result == Ok(()) && outcome.is_same, "{seed}: {outcome:?}");
    }
}

fn kinds() -> impl Iterator<Item = (Turns, Number, bool)> {
    let numbers = |turns| CHANGES.into_iter().map(move |number| (turns, number));
    TURNS.into_iter().flat_map(numbers).flat_map(|(turns, number)| [(turns, number, false), (turns, number, true)])
}

/// A small source of chance, so that everybody who counts gets the same numbers.
struct Chance(u32);

impl Chance {
    fn below(&mut self, end: u32) -> u32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0 % end
    }
}

/// What somebody has in a wallet: how many cards, and what each of them is.
#[derive(Clone, Copy)]
struct Wallet {
    count: u32,
    seed: u32,
    turns_off: bool,
    times: usize,
}

impl Wallet {
    fn new(chance: &mut Chance) -> Self {
        Self {
            count: 1 + chance.below(3),
            seed: 1 + chance.below(1 << 14),
            turns_off: chance.below(2) == 0,
            times: 1 + chance.below(5) as usize,
        }
    }

    /// Phones have a new number each time, and nobody can tell two of them apart. So there is one at most.
    fn cards_a(self) -> Vec<Box<dyn Card>> {
        let mut chance = Chance(self.seed);
        let mut card = |at| -> Box<dyn Card> {
            let seed = chance.below(1 << 24);
            if at == 0 && chance.below(2) == 0 {
                return Renewing::boxed(Number::Renews, move |times| {
                    let [_, a, b, c] = seed.wrapping_add(times).wrapping_mul(0x9E37_79B9).to_be_bytes();
                    Box::new(card_with(a::Uid::Four([8, a, b, c])))
                });
            }
            // The first byte differs in few bits, and is not the one of a phone. No byte is 88, which means that there is more.
            let mut uid = [0x04 | (chance.below(4) << 4) as u8; 10];
            uid[1..].fill_with(|| chance.below(0x88) as u8);
            let length = [4, 7, 10][chance.below(3) as usize];
            Box::new(card_with(a::Uid::new(&uid[..length]).expect("a length that there is")))
        };
        (0..self.count).map(&mut card).collect()
    }

    /// Those that keep their number differ in nothing else. Those that make one up are of a kind of their own, or nobody
    /// could tell them apart. One at most takes no turns.
    fn cards_b(self) -> Vec<Box<dyn Card>> {
        let mut chance = Chance(self.seed);
        let mut card = |at: u32| {
            let turns = TURNS[chance.below(if at == 0 { 3 } else { 2 }) as usize];
            let number = CHANGES[chance.below(3) as usize];
            let application = if number == Number::Stays { KEEPS } else { 10 + at as u8 };
            kind_of_b(turns, number, application, chance.below(1 << 16))
        };
        (0..self.count).map(&mut card).collect()
    }

    fn dialog(self) -> Asking<Waking> {
        Asking::new(Waking::new(self.turns_off, self.times))
    }
}

/// The application of the cards in a wallet that keep their number.
const KEEPS: u8 = 5;

/// Counts how readings of made-up wallets end. Its numbers are for whoever changes how a card is chosen:
/// `cargo test --release --package oxiflipper-nfc --test noise -- --ignored --nocapture`.
#[test]
#[ignore = "it counts for a minute"]
fn wallets() {
    count_wallets::<a::Choosing>(Wallet::cards_a, |card| card.uid.is_random());
    count_wallets::<b::Choosing>(Wallet::cards_b, |card| card.application != [KEEPS; 4]);
}

fn count_wallets<C: Choosing>(cards: fn(Wallet) -> Vec<Box<dyn Card>>, renews: fn(&C::Identity) -> bool)
where
    Asking<Waking>: Dialog<C::Identity>,
{
    let mut chance = Chance(1);
    let [mut clean, mut each, mut often] = [[0_u32; 3]; 3];
    let count = |counts: &mut [u32; 3], outcome: &Outcome| {
        counts[match outcome {
            Outcome { result: Err(_), .. } => 1,
            Outcome { is_same: false, .. } => 2,
            _ => 0,
        }] += 1;
    };
    for at in 0..12_000 {
        let wallet = Wallet::new(&mut chance);
        let outcome = read::<C, _>(renews, wallet.dialog(), cards(wallet), Vec::new(), |_| Harm::None);
        count(&mut clean, &outcome);
        for harmed in (1..=outcome.frames).filter(|_| at % 4 == 0) {
            for harm in [Harm::Lose, Harm::Break] {
                let harm = |frame| if frame == harmed { harm } else { Harm::None };
                count(&mut each, &read::<C, _>(renews, wallet.dialog(), cards(wallet), Vec::new(), harm));
            }
        }
        let harm = |_| if chance.below(24) == 0 { Harm::Lose } else { Harm::None };
        count(&mut often, &read::<C, _>(renews, wallet.dialog(), cards(wallet), Vec::new(), harm));
    }
    println!("{:?}: ended well, ended in trouble, and with another card", C::TECHNOLOGY);
    println!("  nothing is lost: {clean:?}\n  each one, one at a time: {each:?}\n  1 of 24: {often:?}");
    assert_eq!([clean[1..].iter().sum::<u32>(), each[1..].iter().sum()], [0, 0]);
}

/// The application that a Type 4 Tag has, as the NFC Forum's Type 4 Tag specification says.
const NDEF: [u8; 7] = [0xD2, 0x76, 0x00, 0x00, 0x85, 0x01, 0x01];
/// Where its files are, how long a read can be (0x3B), and that the message is in file E104.
const CONTAINER: [u8; 15] = [0, 15, 0x20, 0, 0x3B, 0, 0x34, 4, 6, 0xE1, 4, 1, 0, 0, 0];

struct Type4 {
    message: Vec<u8>,
    file: Option<u16>,
}

impl Application for Type4 {
    fn chosen(&mut self) {
        self.file = None;
    }

    fn command(&mut self, command: &[u8], answer: &mut Message) -> Work {
        let status = match Command::read(command) {
            Some(Command { instruction: 0xA4, parameters: [4, 0], data, .. }) if *data == NDEF => Status::DONE,
            Some(Command { instruction: 0xA4, parameters: [0, 0x0C], data: &[high, low], .. }) => {
                self.file = Some(u16::from_be_bytes([high, low]));
                if matches!(self.file, Some(0xE103 | 0xE104)) { Status::DONE } else { Status::NOT_FOUND }
            }
            Some(Command { instruction: 0xB0, parameters, expects: Some(most), .. }) => {
                let file = if self.file == Some(0xE103) { &CONTAINER[..] } else { &self.message };
                let start = usize::from(u16::from_be_bytes(parameters));
                match file.get(start..file.len().min(start + most as usize)) {
                    Some(part) => {
                        answer.extend(part);
                        Status::DONE
                    }
                    None => Status::WRONG_PLACE,
                }
            }
            Some(_) => Status::NO_SUCH_COMMAND,
            None => Status::WRONG_LENGTH,
        };
        status.end(answer);
        Work::Done
    }

    fn resume(&mut self, _: &mut Message) -> Work {
        Work::Silence
    }
}

/// Reads the message of a Type 4 Tag, in parts of 32 bytes. What it has when it is left is still good.
struct NdefReader {
    stage: usize,
    memory: Vec<u8>,
    seen: Option<Seen<1>>,
    trouble: Option<Trouble>,
}

const PART: usize = 32;

impl Talk for NdefReader {
    fn chosen(&mut self, _: Introduced<'_>) {}

    fn ask(&mut self, message: &mut Message) -> Next {
        if let Some(trouble) = self.trouble {
            return Next::Fail(trouble);
        }
        let select = |file: &'static [u8]| Command {
            class: 0,
            instruction: 0xA4,
            parameters: [0, 0x0C],
            data: file,
            expects: None,
        };
        let read = |start: usize, most: u32| Command {
            class: 0,
            instruction: 0xB0,
            parameters: [(start >> 8) as u8, start as u8],
            data: &[],
            expects: Some(most),
        };
        let command = match (self.stage, &self.seen) {
            (0, _) => Command::select(&NDEF),
            (1, _) => select(&[0xE1, 0x03]),
            (2, _) => read(0, 15),
            (3, _) => select(&[0xE1, 0x04]),
            (_, None) => read(0, 2),
            (_, Some(seen)) => match seen.missing().next() {
                Some(hole) => read(usize::from(hole.start) * PART, PART as u32),
                None => return Next::Over,
            },
        };
        command.write(message);
        Next::Send
    }

    fn told(&mut self, told: Result<&[u8], Trouble>) {
        let data = match told.map(answer) {
            Ok(Some((data, Status::DONE))) => data,
            Ok(_) => return self.trouble = Some(Trouble::Unexpected),
            Err(trouble) => return self.trouble = Some(trouble),
        };
        match (self.stage, &mut self.seen) {
            (2, _) => assert_eq!(data, CONTAINER),
            (4, seen @ None) => {
                self.memory = vec![0; 2 + usize::from(u16::from_be_bytes([data[0], data[1]]))];
                *seen = Some(Seen::new(self.memory.len().div_ceil(PART) as u16));
            }
            (_, Some(seen)) => {
                let at = seen.missing().next().expect("a hole").start;
                self.memory[usize::from(at) * PART..][..data.len()].copy_from_slice(data);
                seen.mark(at);
            }
            _ => {}
        }
        self.stage += 1;
    }
}

#[test]
fn a_type_4_tag_is_read_and_a_cut_reading_is_kept() {
    let message: Vec<u8> = [0, 200].into_iter().chain(0..200).collect();
    let mut card = a::Chip::new(NUMBER, Answering::new(ats(5), Type4 { message: message.clone(), file: None }));
    let ndef = || NdefReader { stage: 0, memory: Vec::new(), seen: None, trouble: None };

    let mut reader = a::Reader::new(Asking::new(ndef()));
    assert!(meet(&mut reader, &mut [(Technology::A, &mut card)], |_| Harm::None, 100));
    assert_eq!(reader.result(), Some(Ok(())));
    assert_eq!(reader.dialog().talk().memory, message);

    // The card is taken away after the first three parts.
    let mut reader = a::Reader::new(Asking::new(ndef()));
    while reader.dialog().talk().seen.as_ref().is_none_or(|seen| seen.count() < 3) {
        meet(&mut reader, &mut [(Technology::A, &mut card)], |_| Harm::None, 1);
    }
    assert!(meet(&mut reader, &mut [], |_| Harm::None, 100));
    assert_eq!(reader.result(), Some(Err(Trouble::Silent)));
    let left = reader.dialog().talk();
    let seen = left.seen.as_ref().expect("it knows how long it is");
    assert_eq!((seen.count(), seen.total(), seen.missing().next()), (3, 7, Some(3..7)));
    assert_eq!(left.memory[..96], message[..96]);
}

#[test]
fn a_reader_says_the_same_until_it_hears_something() {
    let mut reader = a::Reader::new(());
    assert!(matches!(reader.next(), Step::Reset(_)));
    let first = format!("{:?}", reader.next());
    assert_eq!(first, format!("{:?}", reader.next()));
}
