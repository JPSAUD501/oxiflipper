// SPDX-License-Identifier: GPL-3.0-only

//! What an app may do with the radio of 13.56 MHz and when that ends, with our own cards and readers in air that is only
//! memory.

use std::{cell::RefCell, rc::Rc};

use oxiflipper_calls::{NfcRequest, Wave};
use oxiflipper_kit::{
    Ban, By, Came, Ending, Leaves, News, Part, Refusal,
    nfc::{
        Blocks, Card, Checksum, Cycles, Frame, Front, Heard, Listen, Reader, Receive, Reply, Send, Step, Technology, a,
    },
};
use oxiflipper_ports::NearFault;

mod room;

use room::{Room, keep};

const STOPPED: Option<News<'static>> = Some(News::Ended(Part::Nfc, Ending::Stopped));
const NO_KEY: Refusal = Refusal::NotAllowed(Ban::Key);
const BADGE: a::Identity = a::Identity { uid: a::Uid::Four([1, 2, 3, 4]), atqa: [0x00, 0x04], sak: 0x20 };

fn frame(bytes: &[u8]) -> Frame {
    let mut frame = Frame::new();
    frame.extend(bytes);
    frame
}

fn wave(frame: Frame) -> Wave<'static> {
    Wave::new(keep(frame)).expect("it is not cut")
}

fn prepare(start: &'static [u8], answer: Option<Frame>) -> NfcRequest<'static> {
    NfcRequest::Prepare { start, answer: answer.map(wave), is_once: false }
}

/// Asks who is there.
fn ask() -> Send<'static> {
    let listen = Listen { within: Cycles::millis(1), receive: Receive::Checked };
    Send { technology: Technology::A, frame: keep(Frame::short(0x26, 7)), gap: Cycles(0), listen }
}

/// A reader that says these one after the other.
struct Says {
    technology: Technology,
    frames: Vec<Frame>,
    heard: Vec<(Came, Frame)>,
}

impl Says {
    fn new(technology: Technology, frames: impl IntoIterator<Item = Frame>) -> Rc<RefCell<Self>> {
        Rc::new(RefCell::new(Self { technology, frames: frames.into_iter().collect(), heard: vec![] }))
    }

    fn answers(&self) -> Vec<Option<Frame>> {
        self.heard.iter().map(|(came, frame)| (*came == Came::Frame).then(|| frame.clone())).collect()
    }
}

impl Reader for Says {
    fn next(&mut self) -> Step<'_> {
        self.frames.get(self.heard.len()).map_or(Step::Over, |frame| {
            let listen = Listen { within: Cycles::millis(5), receive: Receive::Kept };
            Step::Send(Send { technology: self.technology, frame, gap: Cycles::millis(1), listen })
        })
    }

    fn heard(&mut self, heard: Heard<'_>) {
        let mut frame = Frame::new();
        self.heard.push((Came::of(heard, &mut frame), frame));
    }
}

#[test]
fn nothing_goes_past_the_lock_or_what_somebody_else_has() {
    let room = Room::new();
    let all = [
        NfcRequest::Look,
        NfcRequest::WatchField,
        NfcRequest::HoldField,
        NfcRequest::BeReader,
        NfcRequest::Be(Front::V),
    ];
    room.desk.lock(true);
    for request in all {
        assert_eq!(room.act(request), Err(Refusal::NotAllowed(Ban::Locked)), "{request:?}");
    }
    assert_eq!(room.keep_sending(), Err(Refusal::NotAllowed(Ban::Locked)));
    room.desk.lock(false);
    room.desk.take_away(By::Other);
    for request in all {
        assert_eq!(room.act(request), Err(Refusal::InUse(By::Other)), "{request:?}");
    }
    room.desk.give_back();
    assert!(!room.radio.is_on() && room.radio.acts().is_none());
    assert_eq!(room.hear(), None);

    // What goes on with something that never began, or that is over.
    assert_eq!(room.step(ask()), Err(NO_KEY));
    assert_eq!(room.act(prepare(b"", None)), Err(NO_KEY));
    assert_eq!(room.keep_sending(), Ok(()));
    assert!(room.desk.is_sending());
    room.desk.leave(Leaves::Back);
    assert!(!room.desk.is_sending());
}

/// What sends goes first, and the search for cards begins again after it by itself.
#[test]
fn listening_waits_for_what_sends_and_for_the_lock() {
    let room = Room::new();
    room.radio.hold(Technology::A, a::Chip::new(BADGE, ()));
    assert_eq!(room.act(NfcRequest::Look), Ok(()));
    assert!(!room.desk.is_sending());
    assert_eq!(room.step(ask()).map(|(came, _)| came), Ok(Came::Frame));
    assert_eq!(room.act(NfcRequest::HoldField), Ok(()));
    room.wait(1);
    assert!(room.radio.is_on() && room.desk.is_sending());
    assert_eq!(room.step(ask()), Err(NO_KEY));
    room.desk.leave(Leaves::Back);
    assert!(!room.desk.is_sending());
    assert_eq!(room.hear(), STOPPED);
    assert_eq!(room.step(ask()).map(|(came, _)| came), Ok(Came::Frame));

    // Back is only for what sends.
    room.desk.leave(Leaves::Back);
    assert_eq!(room.hear(), None);
    room.desk.lock(true);
    room.wait(1);
    assert!(!room.radio.is_on());
    assert_eq!(room.step(ask()), Err(NO_KEY));
    room.desk.lock(false);
    assert_eq!(room.step(ask()).map(|(came, _)| came), Ok(Came::Frame));

    // Nobody else waits for the app to be done.
    room.desk.take_away(By::Other);
    room.wait(1);
    assert!(!room.radio.is_on());
    assert_eq!(room.hear(), Some(News::Lost(Part::Nfc, Refusal::InUse(By::Other))));
    room.desk.give_back();
    assert_eq!(room.step(ask()), Err(NO_KEY));
    assert_eq!(room.act(NfcRequest::Look), Ok(()));
    assert_eq!(room.step(ask()).map(|(came, _)| came), Ok(Came::Frame));
}

#[test]
fn a_locked_app_hears_that_it_stopped_and_nothing_else() {
    let room = Room::new();
    assert_eq!(room.act(NfcRequest::WatchField), Ok(()));
    assert_eq!(room.hear(), Some(News::Field(Part::Nfc, None)));
    room.radio.set_other_field(true);
    assert_eq!(room.hear(), Some(News::Field(Part::Nfc, Some(13_560_000))));
    assert!(!room.radio.is_on());
    assert_eq!(room.act(NfcRequest::HoldField), Ok(()));
    room.wait(1);
    room.desk.lock(true);
    assert_eq!(room.hear(), STOPPED);
    room.radio.set_other_field(false);
    assert_eq!(room.hear(), None);
}

#[test]
fn a_chip_that_fails_is_told_once() {
    let room = Room::new();
    assert_eq!(room.act(NfcRequest::WatchField), Ok(()));
    room.radio.fail(NearFault::Stuck);
    assert_eq!(room.hear(), Some(News::Field(Part::Nfc, None)));
    assert_eq!(room.hear(), Some(News::Lost(Part::Nfc, Refusal::Broken)));
    assert_eq!(room.hear(), None);
    assert_eq!(room.act(NfcRequest::BeReader), Ok(()));
    room.radio.fail(NearFault::Bus);
    assert_eq!(room.step(ask()), Err(Refusal::Broken));
    assert_eq!(room.hear(), Some(News::Lost(Part::Nfc, Refusal::Broken)));
}

/// Back ends it in the middle, whatever the app and the card wait for.
#[test]
fn back_ends_what_is_said_at_once() {
    let room = Room::new();
    assert_eq!(room.act(NfcRequest::BeReader), Ok(()));
    room.radio.be_slow(true);
    let answer = room.say(ask());
    room.wait(20);
    assert!(room.radio.is_on() && answer.get().is_none());
    room.desk.leave(Leaves::Back);
    room.wait(0);
    assert!(!room.radio.is_on());
    assert_eq!(answer.get(), Some(Err(NO_KEY)));
    assert_eq!(room.hear(), STOPPED);
    assert_eq!(room.step(ask()), Err(NO_KEY));
}

#[test]
fn an_app_that_closes_leaves_nothing_on() {
    let room = Room::new();
    assert_eq!(room.act(NfcRequest::Look), Ok(()));
    assert_eq!(room.act(NfcRequest::Be(Front::V)), Ok(()));
    room.wait(1);
    assert!(room.radio.acts().is_some());
    assert!(room.rests().get().is_none());
    room.stop();
    room.wait(1);
    assert!(room.radio.acts().is_none());
    assert_eq!(room.act(NfcRequest::HoldField), Ok(()));
    room.close();
    let rests = room.rests();
    room.wait(1);
    assert!(rests.get().is_some());
    assert!(!room.radio.is_on() && room.radio.acts().is_none() && !room.desk.is_sending());
    assert_eq!(room.hear(), None);
}

#[test]
fn an_app_makes_up_a_card_frame_by_frame() {
    let room = Room::new();
    assert_eq!(room.act(NfcRequest::Be(Front::V)), Ok(()));
    let mut odd = Frame::new();
    odd.push_with_parity(0x01, true);
    odd.push_with_parity(0x01, false);
    let checked = |bytes: &[u8]| {
        let mut frame = frame(bytes);
        frame.push_checksum(Checksum::B);
        frame
    };
    // For ISO 15693 a frame with nothing in it is one too, from both sides.
    assert_eq!(room.act(prepare(b"", Some(Frame::new()))), Ok(()));
    assert_eq!(room.act(prepare(&[0x02, 0x20], Some(odd.clone()))), Ok(()));
    let once = NfcRequest::Prepare { start: &[0x02, 0x21], answer: Some(wave(frame(&[7]))), is_once: true };
    assert_eq!(room.act(once), Ok(()));
    let blocks = Blocks { start: &[0x22, 0x20], first: 0, head: &[0], size: 2, memory: &[1, 2, 3, 4] };
    assert_eq!(room.act(NfcRequest::Blocks(blocks)), Ok(()));
    assert_eq!(room.act(NfcRequest::Pages(keep([0; 1022]))), Err(Refusal::NotPossible));
    let twice = [frame(&[0x02, 0x21]), frame(&[0x02, 0x21])];
    let others = [frame(&[0x02, 0x20, 0x05]), checked(&[0x22, 0x20, 1])];
    // Who reads a memory that is ready is no news.
    for (said, answers, told) in [(twice, [frame(&[7]), Frame::new()], 2), (others, [odd, checked(&[0, 3, 4])], 1)] {
        let reader = Says::new(Technology::V, said.clone());
        room.radio.visit(&reader);
        room.wait(20);
        assert_eq!(reader.borrow().answers(), answers.map(Some));
        assert_eq!(room.hear(), Some(News::Field(Part::Nfc, Some(13_560_000))));
        assert_eq!(room.hear(), Some(News::Chosen));
        for frame in &said[..told] {
            assert_eq!(room.hear(), Some(News::Frame(frame)));
        }
        assert_eq!(room.hear(), Some(News::Field(Part::Nfc, None)));
    }

    // More than an app that does not listen has room for. It still hears how it ends.
    for _ in 0..50 {
        room.radio.visit(&Says::new(Technology::V, [frame(&[0x55; 200])]));
    }
    room.wait(500);
    room.desk.leave(Leaves::Back);
    assert_eq!(room.hear(), STOPPED);
}

#[test]
fn an_app_is_the_reader_down_to_the_bit() {
    let room = Room::new();
    assert_eq!(room.act(NfcRequest::BeReader), Ok(()));
    room.radio.hold(Technology::A, a::Chip::new(BADGE, ()));
    // One of the readers of the kit.
    let reader = room.read_with(a::Reader::new(())).expect("the app may");
    assert_eq!((reader.result(), reader.identity()), (Some(Ok(())), Some(&BADGE)));

    // Some bits of a question, a parity that is another one, and a frame with nothing in it, there and back.
    let mut odd = Frame::new();
    odd.push_with_parity(0x01, true);
    room.radio.take_cards();
    let (heard, card) = Hears::new([Frame::short(0x0A, 4), odd.clone(), Frame::new()]);
    room.radio.hold(Technology::V, card);
    for (at, asked) in [Frame::short(0x52, 7), odd.clone(), Frame::new()].into_iter().enumerate() {
        let listen = Listen { within: Cycles::millis(5), receive: Receive::Kept };
        let send = Send { technology: Technology::V, frame: &asked, gap: Cycles(0), listen };
        let answer = [Frame::short(0x0A, 4), odd.clone(), Frame::new()][at].clone();
        assert_eq!(room.step(send), Ok((Came::Frame, answer)));
        assert_eq!(heard.borrow().last(), Some(&asked));
        // It is told when it is late, and not only that nothing came.
        let listen = Listen { within: Cycles(10), ..listen };
        assert_eq!(room.step(Send { listen, ..send }).map(|(came, _)| came), Ok(Came::Silence));
    }
    // The field stays on between the steps.
    room.wait(1_000);
    assert!(room.radio.is_on());
}

/// Keeps what it hears, and answers each with the next of these, twice.
struct Hears {
    answers: Vec<Frame>,
    heard: Rc<RefCell<Vec<Frame>>>,
}

impl Hears {
    fn new(answers: impl IntoIterator<Item = Frame>) -> (Rc<RefCell<Vec<Frame>>>, Self) {
        let heard = Rc::new(RefCell::new(Vec::new()));
        (heard.clone(), Self { answers: answers.into_iter().collect(), heard })
    }
}

impl Card for Hears {
    fn heard(&mut self, frame: &Frame) -> Reply<'_> {
        let mut heard = self.heard.borrow_mut();
        let at = heard.len() / 2;
        heard.push(frame.clone());
        Reply::Send { frame: &self.answers[at], after: Cycles(1000), is_last: false }
    }

    fn field_lost(&mut self) {}
}
