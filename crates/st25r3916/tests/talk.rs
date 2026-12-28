// SPDX-License-Identifier: GPL-3.0-only

//! Our readers and our cards with each other, each through a driver and a chip of its own. The chip is a model made from
//! the data sheet, so this says that the driver uses it as it is described, and not that a real one does the same:
//! `momentum.rs` compares with a driver that runs on real ones.

mod model;

use std::mem::ManuallyDrop;
use std::pin::{Pin, pin};

use model::{
    Answers, Door, Echo, OSCILLATOR, Script, Shared, beside, chip, frame, meet, pass, run, started, step, text, world,
};
use oxiflipper_nfc::a::{self, Identity, Uid};
use oxiflipper_nfc::blocks::{Answering, Application, Asking, Ats, Introduced, Message, Next, Talk, Work};
use oxiflipper_nfc::{Checksum, Cycles, Frame, Reader, Receive, Technology, Trouble, b};
use oxiflipper_st25r3916::{Fault, Guise, Line, Radio};
use proptest::prelude::*;

const FOUR: Uid = Uid::Four([0xDE, 0xAD, 0xBE, 0xEF]);
const SEVEN: Uid = Uid::Seven([4, 0x11, 0x22, 0x33, 0x44, 0x55, 0x66]);
const TEN: Uid = Uid::Ten([5, 0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x78, 0x79]);

fn identity(uid: Uid) -> Identity {
    Identity { uid, atqa: [0x03, 0x04], sak: 0x20 }
}

/// Asks one thing, and keeps the answer.
struct Asker {
    command: Vec<u8>,
    answer: Option<Result<Vec<u8>, Trouble>>,
}

impl Asker {
    fn new(length: usize) -> Asking<Self> {
        Asking::new(Self { command: (0..length).map(|at| at as u8 ^ 0x5A).collect(), answer: None })
    }

    fn is_content(&self) -> bool {
        let turned: Vec<u8> = self.command.iter().rev().copied().collect();
        self.answer == Some(Ok(turned))
    }
}

impl Talk for Asker {
    fn chosen(&mut self, _: Introduced<'_>) {}

    fn ask(&mut self, command: &mut Message) -> Next {
        if self.answer.is_some() {
            return Next::Over;
        }
        command.extend(&self.command);
        Next::Send
    }

    fn told(&mut self, answer: Result<&[u8], Trouble>) {
        self.answer = Some(answer.map(<[u8]>::to_vec));
    }
}

/// Turns every command around.
struct Turning;

impl Application for Turning {
    fn chosen(&mut self) {}

    fn command(&mut self, command: &[u8], answer: &mut Message) -> Work {
        answer.extend(&command.iter().rev().copied().collect::<Vec<_>>());
        Work::Done
    }

    fn resume(&mut self, _: &mut Message) -> Work {
        Work::Done
    }
}

fn turning(uid: Uid) -> a::Chip<Answering<Turning>> {
    // Up to 256 bytes in a frame.
    let ats = Ats::new(&[5, 0x78, 0x80, 0x70, 0x00]).expect("a right one");
    a::Chip::new(identity(uid), Answering::new(ats, Turning))
}

fn read(door: &Door, reader: &mut dyn Reader) {
    run(&door.world, pin!(started(door).reading().talk(reader)), &mut []).expect("it goes on to the end");
}

#[test]
fn a_message_of_any_length_goes_both_ways() {
    for uid in [FOUR, SEVEN, TEN] {
        for length in [1, 13, 100, 253, 254, 264] {
            let world = world();
            let (reader_door, card_door) = (chip(&world), chip(&world));
            let mut reader = a::Reader::new(Asker::new(length));
            let mut card = turning(uid);
            meet((&reader_door, &mut reader), (&card_door, &Guise::A(identity(uid)), &mut card));
            assert_eq!(reader.result(), Some(Ok(())), "{uid:?} {length}");
            assert_eq!(reader.identity(), Some(&identity(uid)));
            assert!(reader.dialog().talk().is_content());
            assert!(reader_door.is_at_rest());
        }
    }
}

#[test]
fn one_card_is_found_among_several() {
    for uids in [[FOUR, SEVEN], [FOUR, Uid::Four([0xDE, 0xAD, 0xBE, 0xEE])], [SEVEN, TEN]] {
        let world = world();
        let door = chip(&world);
        for uid in uids {
            world.borrow_mut().cards.push((Technology::A, Box::new(turning(uid))));
        }
        let mut reader = a::Reader::new(Asker::new(20));
        read(&door, &mut reader);
        assert_eq!(reader.result(), Some(Ok(())), "{uids:?}");
        assert!(reader.is_crowded());
        assert!(reader.dialog().talk().is_content());
    }
}

/// The chip answers for the card while it is chosen, and has to give the turn back when the reader wants the other one.
#[test]
fn a_card_shares_the_field_with_another() {
    let mut found = Vec::new();
    for mine in [Uid::Four([8, 0, 0, 1]), Uid::Four([8, 0, 0, 3])] {
        let world = world();
        let (reader_door, card_door) = (chip(&world), chip(&world));
        let other = Uid::Four([8, 0, 0, 2]);
        world.borrow_mut().cards.push((Technology::A, Box::new(turning(other))));
        let mut card = turning(mine);
        let mut reader = a::Reader::new(Asker::new(20));
        meet((&reader_door, &mut reader), (&card_door, &Guise::A(identity(mine)), &mut card));
        assert_eq!(reader.result(), Some(Ok(())));
        assert!(reader.is_crowded() && reader.dialog().talk().is_content());
        found.push(reader.identity().expect("one of them").uid == mine);
    }
    assert_eq!(found, [true, true], "the reader takes the one with the first bit that is a one");
}

#[test]
fn a_card_of_type_b_is_read() {
    let world = world();
    let door = chip(&world);
    let identity = b::Identity { uid: [1, 2, 3, 4], application: [5, 6, 7, 8], protocol: [0, 0x81, 0x71] };
    let card = b::Chip::new(identity, Answering::new(Ats::default(), Turning));
    world.borrow_mut().cards.push((Technology::B, Box::new(card)));
    let mut reader = b::Reader::new(Asker::new(264));
    read(&door, &mut reader);
    assert_eq!(reader.result(), Some(Ok(())));
    assert!(reader.dialog().talk().is_content());
}

#[test]
fn a_card_sleeps_until_all_are_woken() {
    let halt = with_checksum("5000");
    let choose = with_checksum("9370DEADBEEF22");
    let wake = |all: bool| Frame::short(if all { 0x52 } else { 0x26 }, 7);
    let world = world();
    let (reader_door, card_door) = (chip(&world), chip(&world));
    let questions = [wake(false), choose.clone(), halt, wake(false), wake(true), choose, wake(false), wake(true)];
    let mut reader = Script::new(Technology::A, questions);
    let mut card = turning(FOUR);
    meet((&reader_door, &mut reader), (&card_door, &Guise::A(identity(FOUR)), &mut card));
    let (atqa, sak) = ("0403/16", "20FC70/24");
    let silence = "silence";
    // It was asleep before it was chosen the second time, so it goes back to sleep.
    assert_eq!(reader.heard, [atqa, sak, silence, silence, atqa, sak, silence, atqa]);
}

fn with_checksum(hex: &str) -> Frame {
    let mut frame = frame(hex);
    frame.push_checksum(Checksum::A);
    frame
}

/// As MIFARE Classic does it, from the moment on at which both sides encrypt.
#[test]
fn a_parity_of_its_own_goes_both_ways() {
    let mut question = Frame::new();
    let mut answer = Frame::new();
    for at in 0..18 {
        question.push_with_parity(at * 7, at % 3 == 0);
        answer.push_with_parity(at * 5, at % 5 == 0);
    }
    let world = world();
    let (reader_door, card_door) = (chip(&world), chip(&world));
    let mut reader = Script::new(Technology::A, [Frame::short(0x52, 7), with_checksum("9370DEADBEEF22")])
        .then(Receive::Kept, question.clone())
        .then(Receive::Kept, question.clone());
    let mut card = Answers::new(Cycles(1236), [answer.clone(), Frame::short(0x0A, 4)]);
    meet((&reader_door, &mut reader), (&card_door, &Guise::A(identity(FOUR)), &mut card));
    assert_eq!(reader.heard[2..], [text(&answer), "0A/4".to_owned()]);
    // The chip keeps the parity to itself.
    let without = text(&question).split(" with ").next().expect("the bytes").to_owned();
    assert_eq!(card.heard, [without.clone(), without]);
    assert_eq!((card.chosen, card.lost), (1, 1));
}

#[test]
fn a_card_of_felica_answers_who_is_there() {
    let question = |hex| {
        let mut question = frame(hex);
        question.push_checksum(Checksum::F);
        question
    };
    let guise = Guise::F { system: [0x88, 0xB4], number: [1, 2, 3, 4, 5, 6, 7, 8], abilities: [0xFF; 8] };
    let world = world();
    let (reader_door, card_door) = (chip(&world), chip(&world));
    let questions = [question("0600FFFF0100"), question("060012FC0100"), question("0A060102030405060708")];
    let mut reader = Script::new(Technology::F, questions);
    let mut card = Answers::new(Cycles(4096), [Frame::new(), frame("0C07")]);
    meet((&reader_door, &mut reader), (&card_door, &guise, &mut card));
    let who = "14010102030405060708FFFFFFFFFFFFFFFF88B4";
    assert_eq!(reader.heard[0], text(&question(who)));
    assert_eq!(reader.heard[1..], ["silence", "0C07/16"]);
    assert_eq!((card.chosen, card.heard.len(), card.lost), (1, 2, 1));
}

#[test]
fn iso15693_goes_both_ways() {
    let long = |first: u8| frame(&(0..=255_u8).map(|at| format!("{:02X}", at.wrapping_add(first))).collect::<String>());
    // The flag for the fast answers is the second bit of the first byte. An empty question is only the end of one, and
    // an empty answer only the start.
    let questions = [frame("260100F60A"), long(2), Frame::new(), frame("02")];
    let answers = [long(0), frame("00"), frame("0001"), Frame::new()];
    let world = world();
    let (reader_door, card_door) = (chip(&world), chip(&world));
    let mut reader = Script::new(Technology::V, questions.clone());
    let mut card = Answers::new(Cycles(4352), answers.clone());
    meet((&reader_door, &mut reader), (&card_door, &Guise::V, &mut card));
    assert_eq!(card.heard, questions.each_ref().map(text));
    assert_eq!(reader.heard, answers.each_ref().map(text));
    assert_eq!(card.lost, 1);
}

/// Whoever talks frame by frame can think for longer than two moments can be compared.
#[test]
fn a_field_stays_on_for_a_reader_that_thinks_for_minutes() {
    let world = world();
    let (reader_door, card_door) = (chip(&world), chip(&world));
    let mut card = Answers::new(Cycles(4352), [frame("01"), frame("02")]);
    let mut other = started(&reader_door);
    let mut last = Script::new(Technology::V, [frame("260100")]);
    let talking = async {
        let mut reading = other.reading();
        reading.on(Technology::V).await.expect("the chip is well");
        reading.talk(&mut Script::new(Technology::V, [frame("02")])).await.expect("the chip is well");
        for _ in 0..4 {
            pass(&reader_door, Cycles::millis(50_000)).await;
        }
        let start = reader_door.now();
        reading.talk(&mut last).await.expect("the chip is well");
        reader_door.now().since(start)
    };
    let took = beside((&card_door, &Guise::V, &mut card), talking);
    assert!(took < Cycles::millis(20), "{took:?}");
    assert_eq!((last.heard, card.lost), (vec!["02/8".to_owned()], 0));
}

/// A reader can ask for an answer at a quarter of the rate, where each part of it takes four times as long.
#[test]
fn a_card_of_iso15693_answers_as_fast_as_it_is_asked_to() {
    let world = world();
    let (reader_door, card_door) = (chip(&world), chip(&world));
    let mut reader = Script::new(Technology::V, [frame("0201"), frame("0001")]);
    let mut card = Answers::new(Cycles(4352), [frame("0001E4"), frame("0001E4")]);
    meet((&reader_door, &mut reader), (&card_door, &Guise::V, &mut card));
    let loads = |at: usize, half: u32| {
        let mut halves: Vec<u32> = world.borrow().played[at].edges.iter().map(|edge| edge / half).collect();
        halves.dedup();
        halves
    };
    assert_eq!(loads(0, 256), loads(1, 1024));
}

/// The other coding, which our reader does not use, as ISO15693-2 has it: a pause in one of 256 places for a byte.
#[test]
fn a_card_of_iso15693_hears_a_byte_in_a_pause() {
    let said = [0x26_u8, 0x01, 0x00, 0xFF, 0x80];
    let world = world();
    let (reader_door, card_door) = (chip(&world), chip(&world));
    let mut card = Answers::new(Cycles(4352), []);
    let mut other = started(&reader_door);
    let talking = async {
        let mut reading = other.reading();
        reading.talk(&mut Script::new(Technology::V, [frame("02")])).await.expect("the field is on");
        pass(&reader_door, Cycles::millis(2)).await;
        let start = world.borrow().now + 1000;
        let bytes = said.iter().zip(0..).map(|(byte, at)| 8 + at * 512 + u64::from(*byte) * 2 + 1);
        let places = [0, 7].into_iter().chain(bytes).chain([8 + said.len() as u64 * 512 + 2]);
        // The standard lets the clock of that reader be this far off.
        world.borrow_mut().pause_at(places.map(|place| start + place * 128 * 10_005 / 10_000));
        pass(&reader_door, Cycles::millis(40)).await;
    };
    beside((&card_door, &Guise::V, &mut card), talking);
    assert_eq!(card.heard, ["02/8", "260100FF80/40"]);
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(200))]

    /// Whatever comes out of the air, both sides of ISO15693 go on, and hear what is said after it.
    #[test]
    fn iso15693_goes_on_after_noise(
        noise in prop::collection::vec(1..3000_u64, 0..60),
        loads in prop::collection::vec(any::<bool>(), 1..5000),
    ) {
        let world = world();
        let (reader_door, card_door) = (chip(&world), chip(&world));
        world.borrow_mut().echoes.push_back(Echo { technology: Technology::V, after: 4352, loads });
        let mut card = Answers::new(Cycles(4352), []);
        let mut other = started(&reader_door);
        let mut last = Script::new(Technology::V, [frame("260100")]);
        let talking = async {
            let mut reading = other.reading();
            // The noise can answer, or be so weak that the chip does not hear a start.
            reading.talk(&mut Script::new(Technology::V, [frame("02")])).await.expect("the chip is well");
            let mut at = world.borrow().now;
            let pauses: Vec<u64> = noise.iter().map(|after| { at += after; at }).collect();
            world.borrow_mut().pause_at(pauses);
            pass(&reader_door, Cycles::millis(40)).await;
            reading.talk(&mut last).await.expect("the chip is well");
        };
        beside((&card_door, &Guise::V, &mut card), talking);
        prop_assert_eq!(card.heard.last().map(String::as_str), Some("260100/24"));
        prop_assert_eq!(last.heard, ["silence"]);
    }
}

/// A chip that heard something, and never says that it is over. Momentum waits for it for ever.
#[test]
fn an_answer_that_never_ends_is_broken() {
    let world = world();
    let door = chip(&world);
    world.borrow_mut().cards.push((Technology::A, Box::new(turning(FOUR))));
    let mut radio = started(&door);
    let mut reading = radio.reading();
    door.with(|chip| chip.never_ends = true);
    let mut reader = Script::new(Technology::A, [Frame::short(0x52, 7)]);
    run(&world, pin!(reading.talk(&mut reader)), &mut []).expect("the chip is well");
    assert_eq!(reader.heard, ["broken"]);
    door.with(|chip| chip.never_ends = false);
    let mut reader = a::Reader::new(Asker::new(20));
    run(&world, pin!(reading.talk(&mut reader)), &mut []).expect("the chip is well");
    assert_eq!(reader.result(), Some(Ok(())));
}

/// The chip can lose the end of an answer. Momentum waits 10 ms for it, and goes on.
#[test]
fn a_card_goes_on_after_an_answer_that_never_ends() {
    let world = world();
    let (reader_door, card_door) = (chip(&world), chip(&world));
    let wake = Frame::short(0x52, 7);
    let mut first = Script::new(Technology::A, [wake, with_checksum("9370DEADBEEF22"), frame("3000")]);
    let mut second = Script::new(Technology::A, [frame("3001")]);
    let mut card = Answers::new(Cycles(1236), [frame("0102"), frame("0304")]);
    let mut radio = started(&reader_door);
    let talking = async {
        let mut reading = radio.reading();
        card_door.with(|chip| chip.never_ends = true);
        reading.talk(&mut first).await.expect("the chip is well");
        card_door.with(|chip| chip.never_ends = false);
        pass(&reader_door, Cycles::millis(40)).await;
        reading.talk(&mut second).await.expect("the chip is well");
    };
    beside((&card_door, &Guise::A(identity(FOUR)), &mut card), talking);
    assert_eq!((&first.heard[2..], &second.heard[..]), (&["0102/16".to_owned()][..], &["0304/16".to_owned()][..]));
}

#[test]
fn the_field_of_somebody_else_is_seen() {
    let world = world();
    let (door, other_door) = (chip(&world), chip(&world));
    let mut radio = started(&door);
    let mut other = started(&other_door);
    let mut watching = run(&world, pin!(radio.watch()), &mut []).expect("it watches");
    let mut next = || run(&world, pin!(watching.change()), &mut []);
    assert_eq!(next(), Ok(false));
    let mut reading = other.reading();
    run(&world, pin!(reading.talk(&mut Script::new(Technology::B, [frame("050000")]))), &mut []).expect("it goes on");
    assert_eq!(next(), Ok(true));
    drop(reading);
    assert_eq!(next(), Ok(false));
    drop(watching);
    assert!(door.is_at_rest() && other_door.is_at_rest());
}

/// A reader can take hours to come, and a chip that is gone never says that it did.
#[test]
fn whoever_waits_for_a_reader_is_told_when_the_chip_is_gone() {
    for has_field in [false, true] {
        let world = world();
        let (door, other_door) = (chip(&world), chip(&world));
        let mut radio = started(&door);
        let mut other = started(&other_door);
        let mut reading = other.reading();
        if has_field {
            let mut reader = Script::new(Technology::B, [frame("050000")]);
            run(&world, pin!(reading.talk(&mut reader)), &mut []).expect("it goes on");
        }
        let mut watching = run(&world, pin!(radio.watch()), &mut []).expect("it watches");
        assert_eq!(run(&world, pin!(watching.change()), &mut []), Ok(has_field));
        door.with(|chip| chip.is_gone = true);
        assert_eq!(run(&world, pin!(watching.change()), &mut []), Err(Fault::WrongChip(0xFF)));
        drop(watching);
        assert_eq!(run(&world, pin!(radio.watch()), &mut []).err(), Some(Fault::WrongChip(0xFF)));

        for guise in [Guise::A(identity(FOUR)), Guise::V] {
            door.with(|chip| chip.is_gone = false);
            let mut card = Answers::new(Cycles(4352), []);
            let mut wires = door.clone();
            let mut emulating = pin!(radio.emulate(&guise, &mut card, &mut wires));
            for _ in 0..50 {
                assert!(step(&world, emulating.as_mut(), &mut []).is_none(), "{guise:?}");
            }
            door.with(|chip| chip.is_gone = true);
            assert_eq!(run(&world, emulating, &mut []), Err(Fault::WrongChip(0xFF)), "{guise:?}");
        }
    }
}

#[test]
fn a_field_with_nothing_on_it_stays_until_it_is_dropped() {
    let world = world();
    let (door, other_door) = (chip(&world), chip(&world));
    let mut radio = started(&door);
    let mut other = started(&other_door);
    let mut watching = run(&world, pin!(other.watch()), &mut []).expect("it watches");
    let mut next = || run(&world, pin!(watching.change()), &mut []);
    assert_eq!(next(), Ok(false));
    let mut shining = run(&world, pin!(radio.shine()), &mut []).expect("it goes on");
    assert_eq!((next(), shining.is_on()), (Ok(true), Ok(true)));
    drop(shining);
    assert_eq!(next(), Ok(false));
    assert!(door.is_at_rest());
}

/// A call can be dropped wherever it waits, by a person who leaves. The field is off then, and all goes on from there.
#[test]
fn what_is_dropped_halfway_leaves_the_chip_at_rest() {
    for technology in [Technology::A, Technology::V] {
        let mut count = 0;
        while drop_reader_after(count, technology) {
            count += 1;
        }
        assert!(count > 10, "{count}");
    }
    let mut encrypted = Frame::new();
    (0..4).for_each(|byte| encrypted.push_with_parity(byte, byte == 3));
    let choose = [Frame::short(0x52, 7), with_checksum("9370DEADBEEF22"), frame("3000")];
    for (guise, technology, questions, answer) in [
        (Guise::A(identity(FOUR)), Technology::A, choose.to_vec(), frame("0102")),
        (Guise::A(identity(FOUR)), Technology::A, choose.to_vec(), encrypted),
        (Guise::V, Technology::V, vec![frame("2601")], frame("0001E4")),
    ] {
        let mut count = 0;
        while drop_card_after(count, &guise, technology, &questions, &answer) {
            count += 1;
        }
        assert!(count > 10, "{count}");
    }
}

/// It says whether the reader was not done yet.
fn drop_reader_after(steps: usize, technology: Technology) -> bool {
    let world = world();
    let door = chip(&world);
    world.borrow_mut().cards.push((Technology::A, Box::new(turning(FOUR))));
    // The first job also sets the chip up, and can be dropped in there.
    let mut radio = Radio::new(door.clone(), door.clone());
    let mut first = a::Reader::new(Asker::new(20));
    let mut script = Script::new(Technology::V, [frame(&"02".repeat(200))]);
    let reader: &mut dyn Reader = if technology == Technology::A { &mut first } else { &mut script };
    let is_done = is_done_after(steps, &world, radio.reading().talk(reader));
    assert!(door.is_at_rest());

    let mut reader = a::Reader::new(Asker::new(20));
    run(&world, pin!(radio.reading().talk(&mut reader)), &mut []).expect("it goes on");
    assert_eq!(reader.result(), Some(Ok(())), "after {steps} steps");
    !is_done
}

fn is_done_after<T>(steps: usize, world: &Shared, future: impl Future<Output = T>) -> bool {
    let mut future = pin!(future);
    (0..steps).any(|_| step(world, future.as_mut(), &mut []).is_some())
}

fn drop_card_after(steps: usize, guise: &Guise, technology: Technology, questions: &[Frame], answer: &Frame) -> bool {
    let world = world();
    let (reader_door, card_door) = (chip(&world), chip(&world));
    let mut reader_radio = started(&reader_door);
    let mut card_radio: Radio<Door, Door> = started(&card_door);
    let mut reader = Script::new(technology, questions.to_vec());
    let mut is_done = false;
    {
        let mut card = Answers::new(Cycles(1236), [answer.clone()]);
        let mut wires = card_door.clone();
        let mut emulating = pin!(async {
            let _ = card_radio.emulate(guise, &mut card, &mut wires).await;
        });
        let mut reading = reader_radio.reading();
        let mut talking = pin!(reading.talk(&mut reader));
        for _ in 0..steps {
            let others = &mut [emulating.as_mut() as Pin<&mut dyn Future<Output = ()>>];
            if step(&world, talking.as_mut(), others).is_some() {
                is_done = true;
                break;
            }
        }
    }
    assert!(card_door.is_at_rest() && reader_door.is_at_rest(), "after {steps} steps");

    let mut card = Answers::new(Cycles(1236), [answer.clone()]);
    let mut wires = card_door.clone();
    let mut again = Script::new(technology, questions.to_vec());
    let mut emulating = pin!(async {
        let _ = card_radio.emulate(guise, &mut card, &mut wires).await;
    });
    let others = &mut [emulating.as_mut() as Pin<&mut dyn Future<Output = ()>>];
    run(&world, pin!(reader_radio.reading().talk(&mut again)), others).expect("it goes on");
    assert_ne!(again.heard.last().map(String::as_str), Some("silence"), "after {steps} steps");
    !is_done
}

/// The oscillator can say that it runs between the two transfers that stop the chip.
#[test]
fn what_was_said_to_a_dropped_job_is_not_for_the_next_one() {
    let world = world();
    let door = chip(&world);
    let mut radio = started(&door);
    let now = world.borrow().now;
    door.with(|chip| chip.happen(now, OSCILLATOR));
    assert!(run(&world, pin!(radio.watch()), &mut []).is_ok());
}

/// The processor can start again in the middle of a job, and the chip goes on with it: nobody was there to drop anything.
#[test]
fn a_chip_that_nobody_stopped_is_put_to_rest() {
    let mut works = 0;
    for steps in 0..60 {
        let world = world();
        let door = chip(&world);
        world.borrow_mut().cards.push((Technology::A, Box::new(turning(FOUR))));
        let mut radio = started(&door);
        let mut reader = a::Reader::new(Asker::new(20));
        let mut reading = ManuallyDrop::new(radio.reading());
        is_done_after(steps, &world, reading.talk(&mut reader));
        works += u32::from(!door.is_at_rest());
        assert_eq!(oxiflipper_st25r3916::rest(door.clone()), Ok(()), "after {steps} steps");
        assert!(door.is_at_rest(), "after {steps} steps");
    }
    assert!(works > 10, "{works}");
}
