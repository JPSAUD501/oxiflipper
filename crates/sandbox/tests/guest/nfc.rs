// SPDX-License-Identifier: GPL-3.0-only

//! What reaches the driver of the cards, and what an app hears of it.

use std::cell::RefCell;

use oxiflipper_calls::{Call, Did, Event, Families, NfcRequest, Reader, Request, Rest, Wave, Writer, read_answer};
use oxiflipper_design::{Action, Fact};
use oxiflipper_kit::{
    Ban, Came, Layer, Refusal, Right, Rights,
    nfc::{self, Cycles, Frame, Receive, Step as Does, Technology},
};
use oxiflipper_sandbox::{Drivers, End, Guest, Screen};

use super::{Mute, NOW, OK, Room, Step, left, offers, says, script, write};

const CARD: Rights = Rights::NONE.with(Right::Card);
const NO_RIGHT: Refusal = Refusal::NotAllowed(Ban::Right(Right::Card));

/// Says every frame back, and writes down what it was asked for.
struct Echo<'a>(&'a RefCell<Vec<&'static str>>);

impl Drivers for Echo<'_> {
    async fn nfc(&mut self, request: NfcRequest<'_>) -> Result<(), Refusal> {
        self.0.borrow_mut().push(match request {
            NfcRequest::Read(_) => "read",
            NfcRequest::BeReader => "be reader",
            _ => "something else",
        });
        Ok(())
    }

    async fn nfc_exchange(&mut self, _: Layer, _: &[u8], _: &mut [u8]) -> Result<usize, Refusal> {
        self.0.borrow_mut().push("exchange");
        Ok(usize::MAX)
    }

    async fn nfc_step(&mut self, step: Does<'_>, into: &mut Frame) -> Result<Came, Refusal> {
        self.0.borrow_mut().push("step");
        let Does::Send(send) = step else { return Ok(Came::Silence) };
        into.clone_from(send.frame);
        Ok(Came::Collision { at: 3 })
    }
}

fn put_nfc(to: &mut Writer<'_>, ask: NfcRequest<'_>) {
    to.put(Request::Nfc(Rest::FOLLOWS));
    to.put(ask);
}

fn nfc(ask: NfcRequest<'static>) -> Step {
    Box::new(move |desk, _| left(Call::Ask, write(desk, |to| put_nfc(to, ask))))
}

fn read() -> Step {
    nfc(NfcRequest::Read(Families::default()))
}

fn sends(gap: Cycles) -> Step {
    Box::new(move |desk, _| {
        let frame = Frame::short(0x26, 7);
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
    let play = |named, given, steps| {
        let (screen, heard) = (Screen::new(), RefCell::new(Vec::new()));
        let steps = [offers(Action::press("Read").sends())].into_iter().chain(steps).collect();
        let guest = Guest::new(script(steps), room.home(), Mute, Mute, &screen);
        let mut guest = guest.with_drivers(Echo(&heard), named, given);
        for event in [Event::Look, OK] {
            assert_eq!(room.run(guest.tell(event, NOW, |_| ())), Ok(()));
        }
        heard.take()
    };
    let steps = vec![read(), hears(Some(NO_RIGHT), sends(Cycles(0))), hears(Some(NO_RIGHT), says(Did::Stay, None))];
    assert!(play(Rights::NONE, CARD, steps).is_empty(), "its package does not name it");

    // To send, what counts is the key.
    let steps = vec![
        read(),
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
            let request = NfcRequest::Exchange { layer: Layer::Command, say: &[1], most: 9 };
            nfc(request)(desk, length)
        }),
        // It says that it gave more than there was room for.
        hears(Some(Refusal::Broken), says(Did::Stay, None)),
    ];
    assert_eq!(play(CARD, Rights::NONE, steps), ["be reader", "step", "exchange"]);
}

#[test]
fn an_app_that_is_not_open_only_says_what_is_on_a_card() {
    let room = Room::new();
    let gives =
        |bytes: Vec<u8>| -> Step { Box::new(move |desk, _| left(Call::Next, write(desk, |to| to.raw(&bytes)))) };
    let mut bytes = [0; 64];
    let length = write(&mut bytes, |to| to.put(Fact::new("Saldo", "R$ 4,30")));
    for (answer, end, facts) in [
        (bytes[..length].to_vec(), Ok(()), vec!["R$ 4,30".to_owned()]),
        (bytes[..length - 1].to_vec(), Err(End::Nonsense), vec![]),
    ] {
        let (screen, heard) = (Screen::new(), RefCell::new(Vec::new()));
        let guest =
            Guest::new(script(vec![read(), hears(Some(NO_RIGHT), gives(answer))]), room.home(), Mute, Mute, &screen);
        let mut guest = guest.with_drivers(Echo(&heard), CARD, CARD);
        let mut found = Vec::new();
        let mut hear = |fact: Fact<'_>| found.push(fact.value.to_owned());
        assert_eq!(room.run(guest.explain(NOW, "/ext/nfc/Casa.nfc", &mut hear)), end);
        assert_eq!((found, heard.take().is_empty()), (facts, true));
    }
}
