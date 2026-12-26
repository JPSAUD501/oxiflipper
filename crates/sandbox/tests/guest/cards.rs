// SPDX-License-Identifier: GPL-3.0-only

//! What an app from the card may do with the cards of 125 kHz, the keys that are held to a reader and the chips on one
//! wire.

use oxiflipper_calls::{Commands, Crosses, KeyUse, NfcRequest, Request, Rest, RfidUse, Row, WireUse, read_answer};
use oxiflipper_kit::{
    Ban, KeyRole, Part, Pin, Refusal, Right, Rights, Role, Which, WireTalk,
    rfid::{
        Card, Demodulation, Protocol,
        t5577::{Block, Page},
    },
};
use oxiflipper_sandbox::Drivers;

use super::*;

/// Does all of it, and writes down what that was.
struct Driver<'d>(&'d RefCell<Vec<String>>);

impl Driver<'_> {
    fn note(&self, ask: impl std::fmt::Debug) -> Result<(), Refusal> {
        self.0.borrow_mut().push(format!("{ask:?}"));
        Ok(())
    }
}

impl Drivers for Driver<'_> {
    async fn keep_sending(&mut self, part: Part) -> Result<(), Refusal> {
        self.note(part)
    }

    async fn nfc(&mut self, ask: NfcRequest<'_>) -> Result<(), Refusal> {
        self.note(ask)
    }

    async fn rfid(&mut self, ask: RfidUse<'_>) -> Result<(), Refusal> {
        self.note(ask)
    }

    async fn contact_key(&mut self, ask: KeyUse<'_>) -> Result<(), Refusal> {
        self.note(ask)
    }

    async fn one_wire(&mut self, ask: WireUse<'_>, _: &mut Writer<'_>) -> Result<(), Refusal> {
        self.note(ask)
    }
}

const RIGHTS: Rights = Rights::NONE.with(Right::Card).with(Right::Pins);
const NO_KEY: Result<(), Refusal> = Err(Refusal::NotAllowed(Ban::Key));
const NO: Result<(), Refusal> = Err(Refusal::NotPossible);
const BLOCK: Block = Block { page: Page::First, at: 3, data: 7 };
const LOCK: RfidUse<'static> = RfidUse::LockBlock { block: BLOCK, password: None };

/// What the app asks for, as bytes, and the answer that it gets.
type Asked = (Vec<u8>, Result<(), Refusal>);

fn asked<'a>(group: Request<'_>, ask: impl Crosses<'a>, answer: Result<(), Refusal>) -> Asked {
    let mut bytes = [0; REQUEST];
    let length = write(&mut bytes, |to| {
        to.put(group);
        to.put(ask);
    });
    (bytes[..length].to_vec(), answer)
}

fn rfid(ask: RfidUse<'_>, answer: Result<(), Refusal>) -> Asked {
    asked(Request::Rfid(Rest::FOLLOWS), ask, answer)
}

fn key(ask: KeyUse<'_>, answer: Result<(), Refusal>) -> Asked {
    asked(Request::ContactKey(Rest::FOLLOWS), ask, answer)
}

fn wire(ask: WireUse<'_>, answer: Result<(), Refusal>) -> Asked {
    asked(Request::OneWire(Rest::FOLLOWS), ask, answer)
}

fn nfc(ask: NfcRequest<'_>, answer: Result<(), Refusal>) -> Asked {
    asked(Request::Nfc(Rest::FOLLOWS), ask, answer)
}

/// Asks for all of this with each event, on a picture where OK does this, and gives what got to the driver.
fn play(room: &Room, action: Action<'static>, events: Vec<(Event<'static>, Vec<Asked>)>) -> Vec<String> {
    let (screen, done) = (Screen::new(), RefCell::new(Vec::new()));
    let mut steps = vec![offers(action)];
    let mut told = vec![Event::Look];
    for (event, all) in events {
        told.push(event);
        let mut before = None;
        for (bytes, answer) in all {
            let step: Step = Box::new(move |desk, _| {
                desk[..bytes.len()].copy_from_slice(&bytes);
                left(Call::Ask, bytes.len())
            });
            steps.push(expects(before, step));
            before = Some(answer);
        }
        steps.push(expects(before, offers(action)));
    }
    let guest = Guest::new(script(steps), room.home(), Mute, Mute, &screen);
    let mut guest = guest.with_drivers(Driver(&done), RIGHTS, RIGHTS);
    for event in told {
        assert_eq!(room.run(guest.tell(event, NOW, |_| ())), Ok(()));
    }
    done.take()
}

fn expects(answer: Option<Result<(), Refusal>>, mut then: Step) -> Step {
    Box::new(move |desk, length| {
        if let Some(answer) = answer {
            assert_eq!(read_answer(&mut Reader::new(&desk[..length])), Ok(answer));
        }
        then(desk, length)
    })
}

/// A block that is locked can never be written again.
#[test]
fn a_lock_takes_a_key_each_time_that_says_that_it_is_for_ever() {
    let card = Card::new(Protocol::Em4100, &[1; 5]).expect("it has five bytes");
    let write = || rfid(RfidUse::Write(card), Ok(()));
    let mut keep = [0; 8];
    let length = super::write(&mut keep, |to| to.put(Request::KeepSending(Part::Rfid)));
    let events = vec![
        (OK, vec![(keep[..length].to_vec(), Ok(())), rfid(LOCK, NO_KEY)]),
        (Event::Wake, vec![write(), rfid(LOCK, NO_KEY)]),
    ];
    assert_eq!(play(&Room::new(), Action::press("Write").sends(), events).len(), 2);
    let events = vec![(OK, vec![rfid(LOCK, Ok(()))]), (Event::Wake, vec![rfid(LOCK, NO_KEY)])];
    assert_eq!(play(&Room::new(), Action::press("Lock").sends().commits(), events).len(), 1);
}

#[test]
fn a_key_makes_the_device_a_chip_until_the_app_looks_for_others() {
    let commands = Commands::new(&[]).expect("none are few");
    let be = |answer| wire(WireUse::Be { pin: Pin::C1, number: [1; 8], knows_overdrive: false, commands }, answer);
    let says = |answer| wire(WireUse::Answer { code: 0xBE, says: &[1] }, answer);
    let events = vec![
        (Event::Wake, vec![wire(WireUse::Open(Pin::C1), Ok(())), be(NO_KEY), says(NO_KEY)]),
        (OK, vec![be(Ok(())), says(Ok(()))]),
        (Event::Wake, vec![says(Ok(())), wire(WireUse::Open(Pin::C1), Ok(())), says(NO_KEY)]),
    ];
    assert_eq!(play(&Room::new(), Action::press("Be").sends(), events).len(), 5);
}

/// The kit asks for none of this, but an app is not bound to the kit.
#[test]
fn what_no_blank_and_no_chip_takes_never_gets_to_the_driver() {
    let other = Block { page: Page::Second, at: 4, ..BLOCK };
    let talk = |how, read| wire(WireUse::Talk { how, write: &[], read }, NO);
    let impossible = vec![
        rfid(RfidUse::WriteBlocks { blocks: Row::new(&[]).expect("none are few"), password: None }, NO),
        rfid(RfidUse::WriteBlocks { blocks: Row::new(&[BLOCK; 10]).expect("so many cross"), password: None }, NO),
        rfid(RfidUse::LockBlock { block: other, password: None }, NO),
        rfid(RfidUse::HoldField(13_560_000), NO),
        talk(WireTalk::default(), u16::MAX),
        talk(WireTalk { pause: u32::MAX, ..WireTalk::default() }, 1),
    ];
    let next = wire(WireUse::Next { which: Which::All, after: None }, Ok(()));
    let events = vec![(OK, impossible.into_iter().chain([next]).collect())];
    assert_eq!(play(&Room::new(), Action::press("Lock").sends().commits(), events).len(), 1);
}

#[test]
fn a_driver_gets_no_file_that_the_app_may_not_have() {
    let room = Room::new();
    let field = Demodulation::Ask.field();
    let refused = |trouble| Err(Refusal::File(trouble));
    let record = |file, answer| rfid(RfidUse::Record { file, field }, answer);
    let be = |file, answer| key(KeyUse::Be(KeyRole::File(file)), answer);
    let asks = vec![
        record("/ext/lfrfid/card.ask.raw", refused(Trouble::NotAllowed)),
        record("../other/card.ask.raw", refused(Trouble::BadName)),
        be("/ext/apps_data/other/secret.txt", refused(Trouble::NotAllowed)),
        record("tags/card.ask.raw", Ok(())),
        // What the person chose may be read.
        be("/ext/nfc/Casa.nfc", Ok(())),
        nfc(NfcRequest::Be(Role::File("/ext/nfc/Casa.nfc")), Ok(())),
        nfc(NfcRequest::Save("Casa.nfc"), Ok(())),
    ];
    let done = [
        format!("{:?}", RfidUse::Record { file: "apps_data/mine/tags/card.ask.raw", field }),
        format!("{:?}", KeyUse::Be(KeyRole::File("nfc/Casa.nfc"))),
        format!("{:?}", NfcRequest::Be(Role::File("nfc/Casa.nfc"))),
        format!("{:?}", NfcRequest::Save("apps_data/mine/Casa.nfc")),
    ];
    assert_eq!(play(&room, Action::press("Be").sends(), vec![(OK, asks)]), done);
    assert!(room.device.card.names("apps_data/mine").contains(&"tags".to_owned()), "there is a place for it");
}
