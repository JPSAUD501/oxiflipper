// SPDX-License-Identifier: GPL-3.0-only

//! What an app may do with cards of 13.56 MHz and when that ends, with our own cards and readers in air that is only
//! memory. What they say to each other is tested with each family.

use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

use oxiflipper_calls::{Families, NfcRequest, Wave};
use oxiflipper_kit::{
    self as kit, Ban, By, Came, CardId, Ending, Family, Layer, Leaves, Missing, News, NfcCard, Part, Refusal, Role, Technology,
    nfc::{
        self, Card, Checksum, Cycles, Frame, Front, Heard, Listen, Reader, Receive, Reply, Send, Step, Trouble, a, b,
        blocks::{Answering, Asking, Ats, Introduced, Message, Next, Talk},
    },
};
use oxiflipper_ports::NearFault;
use oxiflipper_ultralight::{Emulated, Model};

mod room;

use room::{Room, keep, text};

const STOPPED: Option<News<'static>> = Some(News::Ended(Part::Nfc, Ending::Stopped));
const NO_KEY: Refusal = Refusal::NotAllowed(Ban::Key);
const ANY: NfcRequest<'static> = NfcRequest::Read(Families::of(&[]));

fn ntag(last: u8) -> &'static mut oxiflipper_ultralight::Card {
    let card = keep(oxiflipper_ultralight::Card::new());
    card.renew(Model::Ntag213, false, [1, 2, 3, 4, 5, last]);
    card
}

fn chip(card: &'static mut oxiflipper_ultralight::Card) -> a::Chip<Emulated<'static>> {
    a::Chip::new(card.identity, Emulated::new(card, 9))
}

fn number(card: &oxiflipper_ultralight::Card) -> CardId {
    CardId::new(card.identity.uid.bytes()).expect("a number")
}

fn frame(bytes: &[u8]) -> Frame {
    let mut frame = Frame::new();
    frame.extend(bytes);
    frame
}

fn wave(frame: Frame) -> Wave<'static> {
    Wave::new(keep(frame)).expect("it is not cut")
}

/// It leaves after so many frames, until there are more.
struct Short<C>(C, Rc<Cell<usize>>);

impl<C: Card> Card for Short<C> {
    fn heard(&mut self, frame: &Frame) -> Reply<'_> {
        let Some(left) = self.1.get().checked_sub(1) else { return Reply::Silence };
        self.1.set(left);
        self.0.heard(frame)
    }

    fn field_lost(&mut self) {
        self.0.field_lost();
    }
}

/// A reader that says these one after the other.
struct Says {
    technology: nfc::Technology,
    frames: Vec<(Frame, Receive)>,
    heard: Vec<(Came, Frame)>,
}

impl Says {
    fn new(technology: nfc::Technology, frames: impl IntoIterator<Item = Frame>) -> Rc<RefCell<Self>> {
        let frames = frames.into_iter().map(|frame| (frame, Receive::Kept)).collect();
        Rc::new(RefCell::new(Self { technology, frames, heard: Vec::new() }))
    }

    fn answers(&self) -> Vec<Option<Frame>> {
        self.heard.iter().map(|(came, frame)| (*came == Came::Frame).then(|| frame.clone())).collect()
    }
}

impl Reader for Says {
    fn next(&mut self) -> Step<'_> {
        self.frames.get(self.heard.len()).map_or(Step::Over, |(frame, receive)| {
            let listen = Listen { within: Cycles::millis(5), receive: *receive };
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
    room.put("a.nfc", ntag(6));
    let card = NfcCard { family: Family::Type4, id: CardId::new(&[1, 2, 3, 4]).expect("a number"), kind: None };
    let all = [
        NfcRequest::Talk(Technology::A),
        NfcRequest::Be(Role::Id(card)),
        NfcRequest::Be(Role::File("a.nfc")),
        NfcRequest::Be(Role::Program { card, history: b"" }),
        NfcRequest::Be(Role::Frames(Front::V)),
        NfcRequest::Write("a.nfc"),
        NfcRequest::HoldField,
        NfcRequest::BeReader,
        ANY,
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
    assert_eq!(room.exchange(Layer::Checked, &[0x30, 0]), Err(NO_KEY));
    assert_eq!(room.act(NfcRequest::Prepare { start: b"", answer: None }), Err(NO_KEY));
    assert_eq!(room.keep_sending(), Ok(()));
    assert!(room.desk.is_sending());
    room.desk.leave(Leaves::Back);
    assert!(!room.desk.is_sending());
}

#[test]
fn a_card_is_read_and_saved_and_leaves() {
    let room = Room::new();
    let card = ntag(6);
    let (id, file) = (number(card), text(card));
    room.radio.hold(nfc::Technology::A, chip(card));
    assert_eq!(room.act(NfcRequest::Save("a.nfc")), Err(Refusal::Missing(Missing::Card)));
    assert_eq!(room.act(ANY), Ok(()));
    let mut before = None;
    let news = loop {
        match room.hear() {
            Some(News::Progress(Part::Nfc, now)) => {
                assert!(before < Some(now) && now <= 100);
                before = Some(now);
            }
            news => break news,
        }
    };
    assert!(before.is_some());
    let Some(News::Card(read)) = news else { panic!("{news:?}") };
    assert_eq!((read.family, read.id, read.kind), (Family::Ultralight, id, Some(([0x00, 0x44], 0x00))));
    // It is there for as long as it is there, and is told once.
    assert_eq!(room.hear(), None);
    assert_eq!(room.act(NfcRequest::Save("a.nfc")), Ok(()));
    assert_eq!(room.hear(), None);
    room.radio.take_cards();
    assert_eq!(room.hear(), Some(News::Gone(Part::Nfc)));
    // The last one can still be saved.
    assert_eq!(room.act(NfcRequest::Save("b.nfc")), Ok(()));
    let lines =
        |text: &str| text.lines().filter(|line| line.starts_with("Page")).map(str::to_owned).collect::<Vec<_>>();
    // A new one has a password that no card tells.
    let wanted = lines(&String::from_utf8(file).expect("a text"));
    assert_eq!(lines(&room.file("a.nfc"))[..wanted.len() - 2], wanted[..wanted.len() - 2]);
    assert_eq!(room.file("a.nfc"), room.file("b.nfc"));

    room.stop();
    room.wait(1);
    assert!(!room.radio.is_on());
    room.radio.hold(nfc::Technology::A, chip(ntag(7)));
    assert_eq!(room.hear(), None);
}

/// What it is, how it talks, and its number.
type Lying = (Family, nfc::Technology, Box<dyn Card>, &'static [u8]);

#[test]
fn each_family_is_found_and_only_the_ones_that_the_app_wants() {
    let mut tag = oxiflipper_iso15693::Card::<[u8; 256]>::new();
    tag.uid = [0xE0, 0x07, 1, 2, 3, 4, 5, 6];
    tag.format(8, 4);
    for at in 0..8 {
        assert!(tag.write(at, &[at as u8; 4]));
    }
    let mut memory = oxiflipper_st25tb::Memory::new(
        oxiflipper_st25tb::Identity { uid: [0xD0, 0x02, 0x1C, 4, 5, 6, 7, 8] },
        oxiflipper_st25tb::Model::St25tb04k,
    );
    (0..memory.model.blocks()).for_each(|at| memory.set(oxiflipper_st25tb::Place::Block(at), [at; 4]));
    memory.set(oxiflipper_st25tb::Place::System, [0xFF; 4]);
    let felica = keep(oxiflipper_felica::Card::<[u8; 1000]>::new());
    let identity =
        oxiflipper_felica::Identity { idm: [1, 2, 3, 4, 5, 6, 7, 8], pmm: [0x00, 0xF1, 0, 0, 0, 1, 0x43, 0] };
    felica.clear(identity, identity.kind());
    let b = b::Identity { uid: [1, 2, 3, 4], application: [0; 4], protocol: [0, 0x70, 0x70] };
    let cards: [Lying; 4] = [
        (
            Family::Iso15693,
            nfc::Technology::V,
            Box::new(oxiflipper_iso15693::Chip::new(keep(tag))),
            &[0xE0, 0x07, 1, 2, 3, 4, 5, 6],
        ),
        (
            Family::St25tb,
            nfc::Technology::B,
            Box::new(oxiflipper_st25tb::Chip::new(memory)),
            &[0xD0, 0x02, 0x1C, 4, 5, 6, 7, 8],
        ),
        (
            Family::Felica,
            nfc::Technology::F,
            Box::new(oxiflipper_felica::Chip::new(felica, 1)),
            &[1, 2, 3, 4, 5, 6, 7, 8],
        ),
        (Family::TypeB, nfc::Technology::B, Box::new(b::Chip::new(b, ())), &[1, 2, 3, 4]),
    ];
    let room = Room::new();
    for (family, technology, card, id) in cards {
        assert_eq!(room.act(ANY), Ok(()));
        room.radio.hold(technology, Boxed(card));
        let news = room.hear_result();
        let Some(News::Card(read)) = news else { panic!("{family:?}: {news:?}") };
        assert_eq!((read.family, read.id.as_slice()), (family, id));
        let others =
            [Family::Ultralight, Family::Type4, Family::Iso15693, Family::St25tb, Family::Felica, Family::TypeB];
        let others: Vec<_> = others.into_iter().filter(|other| *other != family).collect();
        assert_eq!(room.act(NfcRequest::Read(Families::of(&others))), Ok(()));
        assert_eq!(room.hear_result(), None, "{family:?}");
        room.radio.take_cards();
        room.stop();
    }
    // One that nothing here can find.
    assert_eq!(room.act(NfcRequest::Read(Families::of(&[Family::PicoPass]))), Err(Refusal::NotPossible));
}

struct Boxed(Box<dyn Card>);

impl Card for Boxed {
    fn heard(&mut self, frame: &Frame) -> Reply<'_> {
        self.0.heard(frame)
    }

    fn field_lost(&mut self) {
        self.0.field_lost();
    }
}

#[test]
fn a_card_that_leaves_too_early_is_read_in_part() {
    let room = Room::new();
    let card = ntag(6);
    let id = number(card);
    room.radio.hold(nfc::Technology::A, Short(chip(card), Rc::new(Cell::new(14))));
    assert_eq!(room.act(ANY), Ok(()));
    let news = room.hear_result();
    let Some(News::ReadInPart(read, Some(Trouble::Gone))) = news else { panic!("{news:?}") };
    assert_eq!((read.family, read.id), (Family::Ultralight, id));
    assert_eq!(room.hear(), Some(News::Gone(Part::Nfc)));
    // What there is of it is worth keeping.
    assert_eq!(room.act(NfcRequest::Save("half.nfc")), Ok(()));
}

/// What sends goes first, and the search for cards begins again after it by itself.
#[test]
fn listening_waits_for_what_sends_and_for_the_lock() {
    let room = Room::new();
    let card = |news| matches!(news, Some(News::Card(_)));
    room.radio.hold(nfc::Technology::A, chip(ntag(6)));
    assert_eq!(room.act(ANY), Ok(()));
    assert!(card(room.hear_result()));
    assert_eq!(room.act(NfcRequest::HoldField), Ok(()));
    assert_eq!(room.hear(), None);
    assert!(room.radio.is_on() && room.desk.is_sending());
    assert_eq!(room.act(NfcRequest::Save("a.nfc")), Err(Refusal::InUse(By::App(oxiflipper_kit::Part::Nfc))));
    room.desk.leave(Leaves::Back);
    assert!(!room.desk.is_sending());
    assert_eq!(room.hear(), STOPPED);
    assert!(card(room.hear_result()));

    // Back is only for what sends.
    room.desk.leave(Leaves::Back);
    assert_eq!(room.hear(), None);
    room.desk.lock(true);
    room.wait(1);
    assert!(!room.radio.is_on());
    room.wait(5_000);
    assert!(!room.radio.is_on());
    assert_eq!(room.act(ANY), Err(Refusal::NotAllowed(Ban::Locked)));
    room.desk.lock(false);
    // The app knows this one already.
    assert_eq!(room.hear(), None);
    room.desk.lock(true);
    room.radio.take_cards();
    assert_eq!(room.hear(), None);
    room.desk.lock(false);
    assert_eq!(room.hear(), Some(News::Gone(Part::Nfc)));
    room.radio.hold(nfc::Technology::A, chip(ntag(6)));
    assert!(card(room.hear_result()));

    // Nobody else waits for the app to be done.
    room.desk.take_away(By::Other);
    room.wait(1);
    assert!(!room.radio.is_on());
    assert_eq!(room.hear(), Some(News::Lost(Part::Nfc, Refusal::InUse(By::Other))));
    room.desk.give_back();
    assert_eq!(room.hear(), None);
    assert_eq!(room.act(ANY), Ok(()));
    assert!(card(room.hear_result()));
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
    assert_eq!(room.act(ANY), Ok(()));
    room.radio.fail(NearFault::Stuck);
    assert_eq!(room.hear(), Some(News::Lost(Part::Nfc, Refusal::Broken)));
    assert_eq!(room.hear(), None);
    assert_eq!(room.act(NfcRequest::BeReader), Ok(()));
    room.radio.fail(NearFault::Bus);
    let field = Send {
        technology: nfc::Technology::A,
        frame: &Frame::short(0x26, 7),
        gap: Cycles(0),
        listen: Listen { within: Cycles::millis(1), receive: Receive::Checked },
    };
    assert_eq!(room.step(field).map(|(came, _)| came), Err(Refusal::Broken));
    assert_eq!(room.hear(), Some(News::Lost(Part::Nfc, Refusal::Broken)));
}

/// A card that takes messages, and answers each with the same bytes and one more.
struct Echo;

impl nfc::blocks::Application for Echo {
    fn chosen(&mut self) {}

    fn command(&mut self, command: &[u8], answer: &mut Message) -> nfc::blocks::Work {
        answer.extend(command);
        answer.extend(&[0x90]);
        nfc::blocks::Work::Done
    }

    fn resume(&mut self, _: &mut Message) -> nfc::blocks::Work {
        nfc::blocks::Work::Silence
    }
}

const BADGE: a::Identity = a::Identity { uid: a::Uid::Four([1, 2, 3, 4]), atqa: [0x00, 0x04], sak: 0x20 };

#[test]
fn an_app_talks_to_a_card_in_each_layer() {
    let room = Room::new();
    assert_eq!(room.act(NfcRequest::Talk(Technology::A)), Ok(()));
    assert_eq!(room.exchange(Layer::Checked, &[0x30, 0]), Err(Refusal::Missing(Missing::Card)));
    let card = ntag(6);
    let (id, first) = (number(card), card.page(3).expect("a page"));
    room.radio.hold(nfc::Technology::A, chip(card));
    let news = room.hear();
    let Some(News::Card(found)) = news else { panic!("{news:?}") };
    assert_eq!((found.family, found.id), (Family::TypeA, id));
    let answer = room.exchange(Layer::Checked, &[0x30, 3]).expect("four pages");
    assert_eq!((answer.len(), &answer[..4]), (16, &first[..]));
    // The same with the checksums in the hands of the app.
    let asked = {
        let mut asked = frame(&[0x30, 3]);
        asked.push_checksum(Checksum::A);
        keep(asked)
    };
    let bare = room.exchange(Layer::Bare, asked.bytes()).expect("four pages");
    assert_eq!((bare.len(), &bare[..16]), (18, &answer[..]));
    // It says no, and listens again right after that.
    assert_eq!(room.exchange(Layer::Checked, &[0x30, 0xF0]), Err(Refusal::Card(Trouble::Silent)));
    assert_eq!(room.exchange(Layer::Checked, &[0x30, 3]), Ok(answer));
    assert_eq!(room.exchange(Layer::Command, &[0x00]), Err(Refusal::Card(Trouble::OtherKind)));
    assert_eq!(room.exchange(Layer::Checked, keep([0; 255])), Err(Refusal::NotPossible));

    room.radio.take_cards();
    assert_eq!(room.exchange(Layer::Checked, &[0x30, 3]), Err(Refusal::Missing(Missing::Card)));
    assert_eq!(room.hear(), Some(News::Gone(Part::Nfc)));
    room.radio.hold(nfc::Technology::A, a::Chip::new(BADGE, Answering::new(Ats::default(), Echo)));
    assert!(matches!(room.hear(), Some(News::Card(_))));
    let long: &[u8] = keep(std::array::from_fn::<u8, 255, _>(|at| at as u8));
    let answer = room.exchange(Layer::Command, long).expect("an answer");
    assert_eq!((&answer[..255], answer[255]), (long, 0x90));
}

/// Back ends it in the middle, whatever the app and the card wait for.
#[test]
fn back_ends_what_is_said_at_once() {
    let room = Room::new();
    assert_eq!(room.act(NfcRequest::Talk(Technology::A)), Ok(()));
    let answer = room.say(Layer::Checked, &[0x30, 0]);
    room.wait(20);
    assert!(room.radio.is_on() && answer.get().is_none());
    room.desk.leave(Leaves::Back);
    room.wait(0);
    assert!(!room.radio.is_on());
    assert_eq!(answer.get(), Some(Err(NO_KEY)));
    assert_eq!(room.hear(), STOPPED);
    assert_eq!(room.exchange(Layer::Checked, &[0x30, 0]), Err(NO_KEY));

    // What was not ready yet is refused, and nothing of it is told later.
    let began = room.begin(NfcRequest::Be(Role::File("a.nfc")));
    room.desk.leave(Leaves::Panel);
    room.wait(0);
    assert_eq!(began.get(), Some(Err(NO_KEY)));
    assert_eq!(room.hear(), None);
}

#[test]
fn an_app_that_closes_leaves_nothing_on() {
    let room = Room::new();
    assert_eq!(room.act(ANY), Ok(()));
    assert_eq!(room.act(NfcRequest::Be(Role::Frames(Front::V))), Ok(()));
    room.wait(1);
    assert!(room.radio.acts().is_some());
    assert!(room.rests().get().is_none());
    room.close();
    let rests = room.rests();
    room.wait(1);
    assert!(rests.get().is_some());
    assert!(!room.radio.is_on() && room.radio.acts().is_none() && !room.desk.is_sending());
    assert_eq!(room.hear(), None);
}

/// Writes one page.
fn change(card: &oxiflipper_ultralight::Card) -> (Rc<RefCell<Says>>, &'static str) {
    let mut write = frame(&[0xA2, 5, 0xDE, 0xAD, 0xBE, 0xEF]);
    write.push_checksum(Checksum::A);
    let mut frames = choose(card.identity);
    frames.push(write);
    (Says::new(nfc::Technology::A, frames), "Page 5: DE AD BE EF")
}

/// What a reader says until it has chosen this card.
fn choose(card: a::Identity) -> Vec<Frame> {
    let mut frames = vec![Frame::short(0x26, 7)];
    let bytes = card.uid.bytes();
    let parts: Vec<(u8, [u8; 4])> = match bytes.len() {
        4 => vec![(0x93, [bytes[0], bytes[1], bytes[2], bytes[3]])],
        _ => vec![(0x93, [0x88, bytes[0], bytes[1], bytes[2]]), (0x95, [bytes[3], bytes[4], bytes[5], bytes[6]])],
    };
    for (level, part) in parts {
        let mut select = frame(&[level, 0x70]);
        select.extend(&part);
        select.push(part.iter().fold(0, |sum, byte| sum ^ byte));
        select.push_checksum(Checksum::A);
        frames.push(select);
    }
    frames
}

#[test]
fn what_a_reader_writes_gets_beside_the_file() {
    let room = Room::new();
    let card = ntag(6);
    room.put("a.nfc", card);
    assert_eq!(room.act(NfcRequest::Be(Role::File("none.nfc"))), Err(Refusal::File(kit::Trouble::Gone)));
    assert_eq!(room.act(NfcRequest::Be(Role::File("a.nfc"))), Ok(()));
    let before = room.file("a.nfc");
    let (reader, line) = change(card);
    room.radio.visit(&reader);
    for wanted in [News::Field(Part::Nfc, Some(13_560_000)), News::Chosen, News::Field(Part::Nfc, None)] {
        assert_eq!(room.hear(), Some(wanted));
    }
    assert_eq!(reader.borrow().answers().pop().flatten().map(|frame| frame.bits()), Some(4));
    // As soon as the reader has nothing more to say, and without an end to the card.
    room.wait(2_000);
    assert!(room.file("a.shd").contains(line) && !before.contains(line));
    assert!(room.radio.acts().is_some());
    let written = room.device.card.written();
    room.wait(5_000);
    assert_eq!(room.device.card.written(), written);
}
    assert_eq!(room.file("a.nfc"), before);

    // The next time the card has them, until another one takes its place.
    room.desk.leave(Leaves::Back);
    assert_eq!(room.hear(), STOPPED);
    assert_eq!(room.act(NfcRequest::Write("a.nfc")), Ok(()));
    room.radio.hold(nfc::Technology::A, chip(ntag(6)));
    assert_eq!(room.hear_result(), Some(News::Ended(Part::Nfc, Ending::Whole)));
    assert_eq!(page(&room, 5), Some([0xDE, 0xAD, 0xBE, 0xEF]));
    assert_eq!(room.act(ANY), Ok(()));
    assert!(matches!(room.hear_result(), Some(News::Card(_))));
    assert_eq!(room.act(NfcRequest::Save("a.nfc")), Ok(()));
    assert!(room.file("a.nfc").contains(line) && room.device.card.file("a.shd").is_none());

/// The app is told that it is over when the file is right.
#[test]
fn back_waits_for_nothing_and_loses_nothing() {
    for is_card_there in [true, false] {
        let room = Room::new();
        let card = ntag(6);
        room.put("a.nfc", card);
        let (reader, page) = change(card);
        assert_eq!(room.act(NfcRequest::Be(Role::File("a.nfc"))), Ok(()));
        room.radio.visit(&reader);
        room.wait(50);
        assert!(room.device.card.file("a.shd").is_none());
        if !is_card_there {
            room.device.card.pull_out();
        }
        room.desk.leave(Leaves::Back);
        assert!(!room.desk.is_sending());
        let ending = room.hear();
        assert!(room.radio.acts().is_none());
        if is_card_there {
            assert_eq!(ending, STOPPED);
            assert!(room.file("a.shd").contains(page));
        } else {
            assert_eq!(ending, Some(News::Ended(Part::Nfc, Ending::Refused(Refusal::File(kit::Trouble::NoCard)))));
        }
    }
}

/// Says this to a card and keeps what it answers.
struct Asks(&'static [u8], bool, Option<Result<Vec<u8>, Trouble>>);

impl Talk for Asks {
    fn chosen(&mut self, _: Introduced<'_>) {}

    fn ask(&mut self, command: &mut Message) -> Next {
        if std::mem::replace(&mut self.1, true) {
            return Next::Over;
        }
        command.extend(self.0);
        Next::Send
    }

    fn told(&mut self, answer: Result<&[u8], Trouble>) {
        self.2 = Some(answer.map(<[u8]>::to_vec));
    }
}

type Asker = Rc<RefCell<a::Reader<Asking<Asks>>>>;

fn asks(command: &'static [u8]) -> Asker {
    Rc::new(RefCell::new(a::Reader::new(Asking::new(Asks(command, false, None)))))
}

fn answer(reader: &Asker) -> Option<Result<Vec<u8>, Trouble>> {
    reader.borrow().dialog().talk().2.clone()
}

#[test]
fn an_app_answers_for_a_card() {
    let room = Room::new();
    let card = NfcCard { family: Family::Type4, id: CardId::new(&[1, 2, 3, 4]).expect("a number"), kind: None };
    let role = NfcRequest::Be(Role::Program { card, history: b"Oxi" });
    assert_eq!(room.act(role), Ok(()));
    let Some(Front::A(front)) = room.radio.acts() else { panic!("it is no card") };
    assert_eq!((front.uid.bytes(), front.sak), (&[1, 2, 3, 4][..], 0x20));
    // Nobody asked yet.
    assert_eq!(room.act(NfcRequest::Answer(b"early")), Ok(()));
    let reader = asks(b"\x00\xA4\x04\x00");
    room.radio.visit(&reader);
    assert_eq!(room.hear(), Some(News::Field(Part::Nfc, Some(13_560_000))));
    assert_eq!(room.hear(), Some(News::Chosen));
    assert_eq!(room.hear(), Some(News::Asked(b"\x00\xA4\x04\x00")));
    // The reader has to wait, and does.
    room.wait(50);
    assert_eq!(answer(&reader), None);
    assert_eq!(room.act(NfcRequest::Answer(b"\x90\x00")), Ok(()));
    room.wait(20);
    assert_eq!(answer(&reader), Some(Ok(b"\x90\x00".to_vec())));
    assert_eq!(reader.borrow().dialog().ats().historical(), b"Oxi");
    assert_eq!(room.hear(), Some(News::Field(Part::Nfc, None)));

    // One that is never answered does not hang the reader, and what comes then is not for the next one.
    let reader = asks(b"\x01");
    room.radio.visit(&reader);
    room.wait(2_000);
    assert!(matches!(answer(&reader), Some(Err(_))));
    let next = asks(b"\x02");
    room.radio.visit(&next);
    room.wait(50);
    assert_eq!(room.act(NfcRequest::Answer(b"to the first")), Ok(()));
    room.wait(20);
    assert_eq!(answer(&next), None);
    while room.hear_within(10) != Some(News::Asked(b"\x02")) {}
    assert_eq!(room.act(NfcRequest::Answer(b"to the second")), Ok(()));
    room.wait(20);
    assert_eq!(answer(&next), Some(Ok(b"to the second".to_vec())));
}

#[test]
fn an_app_makes_up_a_card_frame_by_frame() {
    let room = Room::new();
    assert_eq!(room.act(NfcRequest::Be(Role::Frames(Front::V))), Ok(()));
    let mut odd = Frame::new();
    odd.push_with_parity(0x01, true);
    odd.push_with_parity(0x01, false);
    let prepare = |start, answer: Option<Frame>| room.act(NfcRequest::Prepare { start, answer: answer.map(wave) });
    // For ISO 15693 a frame with nothing in it is one too, from both sides.
    assert_eq!(prepare(b"", Some(Frame::new())), Ok(()));
    assert_eq!(prepare(&[0x02, 0x20], Some(odd.clone())), Ok(()));
    assert_eq!(prepare(&[0x02], Some(frame(&[7; 255]))), Ok(()));
    assert_eq!(prepare(&[0x03], Some(frame(&[7; 255]))), Ok(()));
    let mut most = 2;
    while prepare(keep([9, most]), Some(frame(&[7; 100]))).is_ok() {
        most += 1;
    }
    assert_eq!(prepare(&[8], Some(frame(&[7; 255]))), Err(Refusal::NotPossible));
    let said = [frame(&[0x02, 0x20, 0x05]), Frame::new(), frame(&[0x02, 0x21])];
    let reader = Says::new(nfc::Technology::V, said.clone());
    room.radio.visit(&reader);
    room.wait(20);
    assert_eq!(reader.borrow().answers(), [Some(odd), Some(Frame::new()), Some(frame(&[7; 255]))]);
    assert_eq!(room.hear(), Some(News::Field(Part::Nfc, Some(13_560_000))));
    assert_eq!(room.hear(), Some(News::Chosen));
    for frame in said {
        assert_eq!(room.hear(), Some(News::Frame(&frame)));
    }
    assert_eq!(room.hear(), Some(News::Field(Part::Nfc, None)));

    // More than an app that does not listen has room for. It still hears how it ends.
    for _ in 0..50 {
        room.radio.visit(&Says::new(nfc::Technology::V, [frame(&[0x55; 200])]));
    }
    room.wait(500);
    room.desk.leave(Leaves::Back);
    assert_eq!(room.hear(), STOPPED);
}

#[test]
fn an_app_is_the_reader_down_to_the_bit() {
    let room = Room::new();
    assert_eq!(room.act(NfcRequest::BeReader), Ok(()));
    let card = ntag(6);
    let id = card.identity;
    room.radio.hold(nfc::Technology::A, chip(card));
    // One of the readers of the kit, with the counter of the card that a family has.
    let reader = room.read_with(a::Reader::new(())).expect("the app may");
    assert_eq!((reader.result(), reader.identity()), (Some(Ok(())), Some(&id)));

    // Some bits of a question, a parity that is another one, and a frame with nothing in it, there and back.
    let mut odd = Frame::new();
    odd.push_with_parity(0x01, true);
    room.radio.take_cards();
    let (heard, card) = Hears::new([Frame::short(0x0A, 4), odd.clone(), Frame::new()]);
    room.radio.hold(nfc::Technology::V, card);
    for (at, asked) in [Frame::short(0x52, 7), odd.clone(), Frame::new()].into_iter().enumerate() {
        let listen = Listen { within: Cycles::millis(5), receive: Receive::Kept };
        let send = Send { technology: nfc::Technology::V, frame: &asked, gap: Cycles(0), listen };
        let answer = [Frame::short(0x0A, 4), odd.clone(), Frame::new()][at].clone();
        assert_eq!(room.step(send), Ok((Came::Frame, answer)));
        assert_eq!(heard.borrow().last(), Some(&asked));
        // It is told when it is late, and not only that nothing came.
        let listen = Listen { within: Cycles(10), ..listen };
        assert_eq!(room.step(Send { listen, ..send }).map(|(came, _)| came), Ok(Came::Silence));
    }
    // The field stays on between the steps, and nothing takes longer than the app may stand still.
    room.wait(1_000);
    assert!(room.radio.is_on());
    let listen = Listen { within: Cycles::millis(6_001), receive: Receive::Kept };
    let send = Send { technology: nfc::Technology::V, frame: &odd, gap: Cycles(0), listen };
    assert_eq!(room.step(send).map(|(came, _)| came), Err(Refusal::NotPossible));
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

#[test]
fn a_file_is_written_to_the_card_that_comes() {
    let room = Room::new();
    let new = ntag(6);
    (4..40).for_each(|at| new.set(at, [at as u8, 1, 2, 3]));
    room.put("new.nfc", new);
    room.put("badge.nfc", &BADGE);
    assert_eq!(room.act(NfcRequest::Write("badge.nfc")), Err(Refusal::NotPossible));
    assert_eq!(room.act(NfcRequest::Write("new.nfc")), Ok(()));
    // It has all the time in the world.
    room.wait(30_000);
    assert!(room.desk.is_sending());
    let left = Rc::new(Cell::new(30));
    room.radio.hold(nfc::Technology::A, Short(chip(ntag(9)), left.clone()));
    room.wait(1_000);
    assert!(room.desk.is_sending() && left.get() == 0);
    // Another one is not written, and the first one goes on where it was.
    room.radio.hold(nfc::Technology::A, chip(ntag(8)));
    room.wait(1_000);
    // Each time that it leaves it has as long to come back.
    left.set(10);
    room.wait(9_000);
    assert!(room.desk.is_sending() && left.get() == 0);
    assert_eq!(page(&room, 39), Some([0; 4]));
    room.radio.take_card();
    left.set(usize::MAX);
    assert_eq!(room.hear_result(), Some(News::Ended(Part::Nfc, Ending::Whole)));
    assert!(!room.desk.is_sending());
    assert_eq!((page(&room, 4), page(&room, 39)), (Some([4, 1, 2, 3]), Some([39, 1, 2, 3])));

    // One that never comes back.
    assert_eq!(room.act(NfcRequest::Write("new.nfc")), Ok(()));
    room.radio.take_cards();
    room.radio.hold(nfc::Technology::A, Short(chip(ntag(9)), Rc::new(Cell::new(30))));
    room.wait(12_000);
    assert_eq!(room.hear_result(), Some(News::Ended(Part::Nfc, Ending::Refused(Refusal::Card(Trouble::Gone)))));
}

fn page(room: &Room, at: u16) -> Option<[u8; 4]> {
    let mut card = oxiflipper_ultralight::Card::new();
    room.radio.look(&mut a::Reader::new(oxiflipper_ultralight::Reading::new(&mut card)));
    card.page(at)
}
