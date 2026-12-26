// SPDX-License-Identifier: GPL-3.0-only

//! Cards and readers for an app behind the wall.

use oxiflipper_calls::{NfcRequest, Wave, Writer, put_reply};
use oxiflipper_design::{Action, Content, Fact, Icon, Key, Message, Name, Picture, Touch, Turn, View};
use oxiflipper_kit::{
    About, App, Ban, Both, Came, Card, Change, Family, Group, Hardware, Language, News, Origin, Over, Part, Refusal,
    Right, Rights, Role, Scene, With,
    cards::st25tb,
    nfc::{Frame, Front, Listen, Send, Step, Technology},
};
use oxiflipper_stage::{Slot, Stage, explain};

use super::Crossed;

/// What the firmware does with such a request.
pub fn answer(to: &mut Writer<'_>, hardware: &mut dyn Hardware, request: NfcRequest<'_>) {
    let nfc = hardware.nfc();
    let done = match request {
        NfcRequest::Read(families) => nfc.read(&families.iter().collect::<Vec<_>>()),
        NfcRequest::Save(file) => nfc.save(file),
        NfcRequest::Talk(with) => nfc.talk(with),
        NfcRequest::Exchange { layer, say, most } => {
            let mut bytes = vec![0; most.into()];
            let given = nfc.exchange(layer, say, &mut bytes);
            return put(to, given, |to, count| to.put(&bytes[..count]));
        }
        NfcRequest::Be(card) => nfc.be(card),
        NfcRequest::Answer(answer) => nfc.answer(answer),
        NfcRequest::Write(file) => nfc.write(file),
        NfcRequest::WatchField => nfc.watch_field(),
        NfcRequest::HoldField => nfc.hold_field(),
        NfcRequest::BeReader => nfc.be_reader(),
        NfcRequest::Send { technology, frame, gap, within, receive } => {
            let (frame, listen) = (&frame_of(frame), Listen { within, receive });
            return step(to, hardware, Step::Send(Send { technology, frame, gap, listen }));
        }
        NfcRequest::Reset(time) => return step(to, hardware, Step::Reset(time)),
        NfcRequest::Prepare { start, answer } => nfc.prepare(start, answer.map(frame_of).as_ref()),
        NfcRequest::Stop => {
            hardware.stop(Part::Nfc);
            Ok(())
        }
        NfcRequest::KeepSending => hardware.keep_sending(Part::Nfc),
    };
    put(to, done, |_, ()| {});
}

fn frame_of(wave: Wave<'_>) -> Frame {
    let mut frame = Frame::new();
    wave.put_in(&mut frame);
    frame
}

fn step(to: &mut Writer<'_>, hardware: &mut dyn Hardware, step: Step<'_>) {
    let mut heard = Frame::new();
    let came = hardware.nfc().step(step, &mut heard);
    put(to, came, |to, came| {
        to.put(came);
        if let Came::Frame | Came::Collision { .. } = came {
            to.put(Wave::new(&heard).expect("it was heard whole"));
        }
    });
}

/// A refusal, or none and what came of it.
fn put<T>(to: &mut Writer<'_>, done: Result<T, Refusal>, more: impl FnOnce(&mut Writer<'_>, T)) {
    put_reply(to, Ok(()));
    match done {
        Ok(done) => {
            to.put(None::<Refusal>);
            more(to, done);
        }
        Err(refusal) => to.put(Some(refusal)),
    }
}

/// OK reads a ticket and keeps what is in its block 7, and Right is a card that learns what it is asked.
struct Tickets;

impl App for Tickets {
    const ABOUT: About = About {
        id: "tickets",
        name: Both { english: "Tickets", portuguese: "Bilhetes" },
        purpose: Both { english: "Reads tickets", portuguese: "Lê bilhetes" },
        group: Group::Nfc,
        folder: "tickets",
        old_folder: None,
        origin: Origin::Behavior { source: "", authors: "" },
    };
    const RIGHTS: Rights = Rights::NONE.with(Right::Card);
    const SCENES: &'static [Scene] = &[];
    const EXPLAINS: &'static [Family] = &[Family::St25tb];

    fn open(_: Option<&str>, _: &mut With<'_>) -> Self {
        Self
    }

    fn show(&self, _: Language, show: &mut dyn FnMut(&View<'_>)) {
        let message = Message { picture: Picture::Icon(Icon::Card), heading: "", body: "", progress: None };
        let sends = |words| Some(Action::press(words).sends());
        show(&View {
            action: sends("Read"),
            right: sends("Be"),
            ..View::new(Name("Ticket"), Content::Message(message))
        });
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, with: &mut With<'_>) -> Change {
        let nfc = with.hardware.nfc();
        if is_ok {
            let mut reader = st25tb::Reader::new(st25tb::Reading::default());
            assert_eq!(nfc.run(&mut reader), Err(Refusal::NotAllowed(Ban::Key)));
            assert_eq!(nfc.be_reader(), Ok(()));
            while !nfc.run(&mut reader).expect("a key began it") {}
            let memory = reader.dialog().memory().expect("there is a ticket");
            let seventh = memory.get(st25tb::Place::Block(7)).expect("it was read");
            let mut left = &seventh[..];
            let saved = with.files.save("read.bin", Over::Itself, &mut |into| {
                let count = left.len();
                into[..count].copy_from_slice(left);
                left = &[];
                count
            });
            assert_eq!(saved, Ok(()));
        } else if touch == Touch::Press(Key::Right) {
            assert_eq!(nfc.be(Role::Frames(Front::V)), Ok(()));
        }
        Change::Progress
    }

    fn back(&mut self, _: &mut With<'_>) -> Option<Change> {
        None
    }

    fn news(&mut self, news: News<'_>, with: &mut With<'_>) -> Change {
        if let News::Frame(asked) = news {
            assert_eq!(with.hardware.nfc().prepare(asked.bytes(), Some(asked)), Ok(()));
        }
        Change::Progress
    }

    fn explain(file: &str, with: &mut With<'_>, tell: &mut dyn FnMut(Fact<'_>)) {
        let mut start = [0; 2];
        for (at, name) in ["Trips left", "Zone"].into_iter().enumerate() {
            // The file is read between two facts, on the same desk.
            assert_eq!(with.files.read(file, 2 * at as u32, &mut start), Ok(2));
            tell(Fact::new(name, str::from_utf8(&start).expect("they are digits")));
        }
    }
}

fn stage() -> Stage<Crossed<Tickets>> {
    Stage::new(Slot::new(Card::In(&[])), Language::English, Turn::Landscape)
}

#[test]
fn an_app_behind_the_wall_reads_a_card_in_its_own_way() {
    let mut stage = stage();
    let identity = st25tb::Identity { uid: [0xD0, 0x02, 0x1C, 0x44, 0x55, 0x66, 0x77, 1] };
    let model = st25tb::Model::St25tb04k;
    let mut memory = st25tb::Memory::new(identity, model);
    for block in 0..model.blocks() {
        memory.set(st25tb::Place::Block(block), [block, 1, 2, 3]);
    }
    memory.set(st25tb::Place::System, [0xFF; 4]);
    stage.change_bench(|bench| bench.near = vec![(Technology::B, Box::new(st25tb::Chip::new(memory)))]);
    stage.press(Key::Ok);
    assert_eq!(stage.slot().bytes("read.bin"), Some(&[7, 1, 2, 3][..]));
}

#[test]
fn an_app_behind_the_wall_is_a_card_of_its_own() {
    let mut stage = stage();
    stage.press(Key::Right);
    let mut asked = Frame::new();
    asked.push_with_parity(0x01, true);
    asked.push_with_parity(0x20, true);
    assert_eq!(stage.reader_says(&asked), None);
    assert_eq!(stage.reader_says(&asked), Some(asked));
}

#[test]
fn an_app_behind_the_wall_says_what_is_on_a_card() {
    let mut slot = Slot::new(Card::In(&[]));
    slot.choose("/ext/nfc/Bus.nfc", b"3042");
    let facts = explain::<Crossed<Tickets>>(slot, "/ext/nfc/Bus.nfc", Language::English);
    let facts: Vec<(&str, &str)> = facts.iter().map(|(name, value)| (name.as_str(), value.as_str())).collect();
    assert_eq!(facts, [("Trips left", "30"), ("Zone", "42")]);
}
