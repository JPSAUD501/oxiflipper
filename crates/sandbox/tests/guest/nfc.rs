// SPDX-License-Identifier: GPL-3.0-only

//! What reaches the driver of the cards, and what an app hears of it.

use std::cell::RefCell;

use oxiflipper_calls::{Call, Did, Event, NfcRequest, Reader, Request, Rest, Wave, Writer, read_answer, read_facts};
use oxiflipper_design::{Action, Fact};
use oxiflipper_kit::{
    Ban, Came, Refusal, Right, Rights,
    nfc::{self, Cycles, Frame, Receive, Technology},
};
use oxiflipper_sandbox::{Drivers, End, Guest, Screen, Window};

use super::{Mute, NOW, OK, Room, Step, left, offers, says, script, tell, with, write};

const CARD: Rights = Rights::NONE.with(Right::Card);
const NO_RIGHT: Refusal = Refusal::NotAllowed(Ban::Right(Right::Card));

/// Says every frame back, and writes down what it was asked for.
struct Echo<'a>(&'a RefCell<Vec<&'static str>>);

impl Drivers for Echo<'_> {
    async fn nfc(&mut self, request: NfcRequest<'_>) -> Result<(), Refusal> {
        self.0.borrow_mut().push(match request {
            NfcRequest::Look => "look",
            NfcRequest::BeReader => "be reader",
            _ => "something else",
        });
        Ok(())
    }

    async fn nfc_step(&mut self, ask: NfcRequest<'_>, then: &mut dyn FnMut(Came, &Frame)) -> Result<(), Refusal> {
        self.0.borrow_mut().push("step");
        let mut said = Frame::new();
        let came = if let NfcRequest::Send { frame, .. } = ask {
            frame.put_in(&mut said);
            Came::Collision { at: 3 }
        } else {
            Came::Silence
        };
        then(came, &said);
        Ok(())
    }
}

fn put_nfc(to: &mut Writer<'_>, ask: NfcRequest<'_>) {
    to.put(Request::Nfc(Rest::FOLLOWS));
    to.put(ask);
}

fn nfc(ask: NfcRequest<'static>) -> Step {
    Box::new(move |desk, _| left(Call::Ask, write(desk, |to| put_nfc(to, ask))))
}

fn look() -> Step {
    nfc(NfcRequest::Look)
}

fn sends(gap: Cycles) -> Step {
    says_frame(gap, Frame::short(0x26, 7))
}

fn says_frame(gap: Cycles, frame: Frame) -> Step {
    Box::new(move |desk, _| {
        let (technology, receive) = (Technology::A, Receive::Collisions);
        let frame = Wave::new(&frame).expect("it is whole");
        let request = NfcRequest::Send { technology, frame, gap, within: Cycles(2_000), receive };
        left(Call::Ask, write(desk, |to| put_nfc(to, request)))
    })
}

/// It was refused like this, or not at all.
fn hears(refusal: Option<Refusal>, mut then: Step) -> Step {
    Box::new(move |desk, length| {
        assert_eq!(read_answer(&mut Reader::new(&desk[..length])), Ok(refusal.map_or(Ok(()), Err)));
        then(desk, length)
    })
}

#[test]
fn a_driver_only_hears_what_an_app_may_and_what_can_be_done() {
    let room = Room::new();
    let play = |action: Action<'static>, named, given, steps| {
        let (screen, heard) = (Screen::new(), RefCell::new(Vec::new()));
        let steps = [offers(action)].into_iter().chain(steps).collect();
        let window = &Window::new(named, given);
        let mut guest = Guest::new(script(steps), room.home(), &room.served, Mute, Mute, &screen, window);
        for event in [Event::Look, OK] {
            assert_eq!(room.run(with(window, Echo(&heard), tell(&mut guest, event, NOW, |_| ()))), Ok(()));
        }
        heard.take()
    };
    let (sends_it, locks) = (Action::press("Read").sends(), Action::press("Lock").sends().commits());
    let steps = vec![look(), hears(Some(NO_RIGHT), sends(Cycles(0))), hears(Some(NO_RIGHT), says(Did::Stay, None))];
    assert!(play(sends_it, Rights::NONE, CARD, steps).is_empty(), "its package does not name it");

    // To send, what counts is the key.
    let steps = vec![
        look(),
        hears(Some(NO_RIGHT), nfc(NfcRequest::BeReader)),
        hears(None, sends(nfc::Cycles::millis(7_000))),
        hears(Some(Refusal::NotPossible), sends(Cycles(0))),
        Box::new(|desk, length| {
            let mut from = Reader::new(&desk[..length]);
            assert_eq!(read_answer(&mut from), Ok(Ok(())));
            assert_eq!(from.take(), Ok(Came::Collision { at: 3 }));
            let mut frame = Frame::new();
            from.take::<Wave<'_>>().expect("a frame").put_in(&mut frame);
            assert_eq!(frame, Frame::short(0x26, 7));
            says(Did::Stay, None)(desk, length)
        }),
    ];
    assert_eq!(play(sends_it, CARD, Rights::NONE, steps), ["be reader", "step"]);

    // Who only looks writes nothing, and what is for ever takes a key that says so, each time.
    let page = |page| {
        let mut frame = Frame::new();
        frame.extend(&[0xA2, page, 0, 0, 0xFF, 0xFF, 0, 0]);
        says_frame(Cycles(0), frame)
    };
    let no_key = Some(Refusal::NotAllowed(Ban::Key));
    let steps = vec![
        look(),
        hears(None, sends(Cycles(0))),
        hears(None, page(9)),
        hears(no_key, nfc(NfcRequest::BeReader)),
        hears(None, page(9)),
        hears(None, page(2)),
        hears(no_key, says(Did::Stay, None)),
    ];
    assert_eq!(play(sends_it, CARD, CARD, steps), ["look", "step", "be reader", "step"]);
    let steps = vec![
        nfc(NfcRequest::BeReader),
        hears(None, page(2)),
        hears(None, page(2)),
        hears(no_key, page(9)),
        hears(None, says(Did::Stay, None)),
    ];
    assert_eq!(play(locks, CARD, CARD, steps), ["be reader", "step", "step"]);
}

#[test]
fn an_app_that_is_not_open_only_says_what_is_on_a_card() {
    let room = Room::new();
    let gives =
        |bytes: Vec<u8>| -> Step { Box::new(move |desk, _| left(Call::Next, write(desk, |to| to.raw(&bytes)))) };
    let mut bytes = [0; 64];
    let length = write(&mut bytes, |to| to.put(Fact::new("Saldo", "R$ 4,30")));
    for (answer, facts) in
        [(bytes[..length].to_vec(), Ok(vec!["R$ 4,30".to_owned()])), (bytes[..length - 1].to_vec(), Err(End::Nonsense))]
    {
        let (screen, heard) = (Screen::new(), RefCell::new(Vec::new()));
        let window = &Window::new(CARD, CARD);
        let steps = vec![look(), hears(Some(NO_RIGHT), gives(answer))];
        let mut guest = Guest::new(script(steps), room.home(), &room.served, Mute, Mute, &screen, window);
        let said = room.run(with(window, Echo(&heard), guest.explain(&NOW, "/ext/nfc/Casa.nfc")));
        let found = said.map(|said| {
            let mut found = Vec::new();
            read_facts(said, &mut |fact| found.push(fact.value.to_owned())).expect("it was looked at");
            found
        });
        assert_eq!((found, heard.take().is_empty()), (facts, true));
    }
}
