// SPDX-License-Identifier: GPL-3.0-only

//! Asks for the cards and readers of 13.56 MHz as no app should, with messages that it writes by hand. Which of it is said
//! by the file that it is opened with. It is for `firmware/examples/app_nfc_test.rs`.

#![no_std]
#![no_main]
#![allow(unsafe_code)]

use core::{arch::asm, slice::from_raw_parts_mut};

use oxiflipper_calls::{Call, DESK, Families, NfcRequest, Reader, Request, Rest, Wave, Writer, read_answer};
use oxiflipper_design::{Action, Content, Icon, Line, Message, Picture, Touch, View};
use oxiflipper_firmware_apps::app;
use oxiflipper_kit::{
    About, App, Ban, Both, CardId, Change, Family, Group, Language, Layer, NfcCard, Origin, Part, Refusal, Right,
    Rights, Role, Scene, Technology, With,
    nfc::{self, Cycles, Frame, Front, Receive},
};

app!(Hostile, stack: 4096);

#[derive(Clone, Copy, PartialEq)]
enum Deed {
    /// Everything that sends, from a key that does not.
    NoKey,
    /// What is too long, too late or not begun.
    TooMuch,
    /// A frame that says it has more bits than there is desk.
    BadFrame,
    /// Bytes from nowhere, while it is a reader.
    Noise,
    StepForever,
    BeginForever,
    LongStep,
}

struct Hostile {
    deed: Deed,
    /// How often it was refused as it has to be.
    refused: u32,
}

impl App for Hostile {
    const ABOUT: About = About {
        id: "nfc_hostile",
        name: Both { english: "Hostile", portuguese: "Hostil" },
        purpose: Both { english: "Asks for too much", portuguese: "Pede demais" },
        group: Group::Tools,
        folder: "nfc_hostile",
        old_folder: None,
        origin: Origin::Behavior { source: "", authors: "" },
    };
    const RIGHTS: Rights = Rights::NONE.with(Right::Card);
    const SCENES: &'static [Scene] = &[];

    fn open(file: Option<&str>, _: &mut With<'_>) -> Self {
        let deed = match file {
            Some("/too much") => Deed::TooMuch,
            Some("/bad frame") => Deed::BadFrame,
            Some("/noise") => Deed::Noise,
            Some("/step forever") => Deed::StepForever,
            Some("/begin forever") => Deed::BeginForever,
            Some("/long step") => Deed::LongStep,
            _ => Deed::NoKey,
        };
        Self { deed, refused: 0 }
    }

    fn show(&self, language: Language, show: &mut dyn FnMut(&View<'_>)) {
        let body = Line::from_format(format_args!("{}", self.refused));
        let picture = Picture::Icon(Icon::Warning);
        let message = Message { picture, heading: "Still here", body: body.as_str(), progress: None };
        let action = Action::press("Go");
        let action = Some(if self.deed == Deed::NoKey { action } else { action.sends() });
        show(&View { action, ..View::new(*Self::ABOUT.name.of(language), Content::Message(message)) });
    }

    fn touch(&mut self, _: Touch, _: bool, with: &mut With<'_>) -> Change {
        self.refused = match self.deed {
            Deed::NoKey => {
                let is_right = |request: &NfcRequest<'_>| ask(*request) == Some(Refusal::NotAllowed(Ban::Key));
                let may_not_keep = keep_sending() == Some(Refusal::NotAllowed(Ban::Key));
                sends().iter().filter(|request| is_right(request)).count() as u32 + u32::from(may_not_keep)
            }
            Deed::TooMuch => too_much(),
            Deed::BadFrame => {
                ask(NfcRequest::BeReader);
                // `Send`, of type A.
                call(|to| {
                    to.put(Request::Nfc(Rest::FOLLOWS));
                    to.raw(&[10, 0, 0xFF, 0xFF]);
                });
                0
            }
            Deed::Noise => {
                ask(NfcRequest::BeReader);
                loop {
                    let count = with.random.below(40);
                    call(|to| {
                        to.put(Request::Nfc(Rest::FOLLOWS));
                        to.raw(&[with.random.below(13) as u8]);
                        (0..count).for_each(|_| to.raw(&[(with.random.below(4) * with.random.below(86)) as u8]));
                    });
                }
            }
            Deed::StepForever => {
                ask(NfcRequest::BeReader);
                loop {
                    ask(asks_all(&Frame::short(0x26, 7), Cycles::millis(5)));
                }
            }
            Deed::BeginForever => loop {
                keep_sending();
                for request in sends() {
                    ask(request);
                    ask(NfcRequest::Read(Families::default()));
                }
            },
            Deed::LongStep => {
                ask(NfcRequest::BeReader);
                let is_ended = ask(asks_all(&Frame::short(0x26, 7), Cycles::millis(5_900)));
                u32::from(is_ended == Some(Refusal::NotAllowed(Ban::Key)))
            }
        };
        Change::Moved
    }

    fn back(&mut self, _: &mut With<'_>) -> Option<Change> {
        None
    }
}

fn asks_all(frame: &Frame, within: Cycles) -> NfcRequest<'_> {
    let frame = Wave::new(frame).unwrap_or_else(|| panic!("it is short"));
    NfcRequest::Send { technology: nfc::Technology::A, frame, gap: Cycles(0), within, receive: Receive::Checked }
}

fn card() -> NfcCard {
    let id = CardId::new(&[4, 1, 2, 3, 4, 5, 6]).unwrap_or_else(|| panic!("it is short"));
    NfcCard { family: Family::Type4, id, kind: None }
}

fn sends() -> [NfcRequest<'static>; 12] {
    static EMPTY: Frame = Frame::new();
    [
        NfcRequest::Talk(Technology::A),
        NfcRequest::Exchange { layer: Layer::Command, say: &[0], most: 9 },
        NfcRequest::Be(Role::Id(card())),
        NfcRequest::Be(Role::Ntag { id: card().id, memory: &[3, 0] }),
        NfcRequest::Be(Role::Program { card: card(), history: &[] }),
        NfcRequest::Answer(&[0x90, 0]),
        NfcRequest::Be(Role::Frames(Front::V)),
        NfcRequest::Prepare { start: &[], answer: None },
        NfcRequest::Write("Card.nfc"),
        NfcRequest::HoldField,
        NfcRequest::BeReader,
        asks_all(&EMPTY, Cycles::millis(1)),
    ]
}

/// How many of these were refused with the right reason.
fn too_much() -> u32 {
    const NAME: &str = match core::str::from_utf8(&[b'n'; 900]) {
        Ok(name) => name,
        Err(_) => "",
    };
    let short = Frame::short(0x26, 7);
    let is_not_possible = |request: NfcRequest<'_>| u32::from(ask(request) == Some(Refusal::NotPossible));
    let mut right = u32::from(matches!(ask(NfcRequest::Save(NAME)), Some(Refusal::File(_))));
    right += u32::from(matches!(ask(NfcRequest::Be(Role::File(NAME))), Some(Refusal::File(_))));
    right += is_not_possible(NfcRequest::Be(Role::Ntag { id: card().id, memory: &[0; 900] }));
    right += is_not_possible(NfcRequest::Be(Role::Program { card: card(), history: &[0; 200] }));

    let is_no_key = |request: NfcRequest<'_>| u32::from(ask(request) == Some(Refusal::NotAllowed(Ban::Key)));
    right += is_no_key(NfcRequest::Exchange { layer: Layer::Bare, say: &[0x30], most: 9 });
    right += is_no_key(asks_all(&short, Cycles::millis(1)));

    ask(NfcRequest::Talk(Technology::V));
    right += is_not_possible(NfcRequest::Exchange { layer: Layer::Command, say: &[0], most: 9 });
    right += is_not_possible(NfcRequest::Exchange { layer: Layer::Bare, say: &[0; 300], most: u16::MAX });
    ask(NfcRequest::BeReader);
    right += is_not_possible(asks_all(&short, Cycles(u32::MAX)));
    right + is_not_possible(NfcRequest::Reset(Cycles::millis(6_001)))
}

/// Why the firmware refused it, or nothing.
fn ask(request: NfcRequest<'_>) -> Option<Refusal> {
    refusal(call(|to| {
        to.put(Request::Nfc(Rest::FOLLOWS));
        to.put(request);
    }))
}

fn keep_sending() -> Option<Refusal> {
    refusal(call(|to| to.put(Request::KeepSending(Part::Nfc))))
}

fn refusal(answer: &[u8]) -> Option<Refusal> {
    read_answer(&mut Reader::new(answer)).unwrap_or_else(|_| panic!("no refusal, and not none")).err()
}

/// Asks with whatever this writes on the desk, which is right after the stack.
fn call(write: impl FnOnce(&mut Writer<'_>)) -> &'static [u8] {
    let desk = ((&raw const STACK).addr() + size_of_val(&STACK)) as *mut u8;
    // SAFETY: the app has one thread. What it answers with is written there only once this is over, and what this gave back
    // is not looked at after the next one.
    let desk = unsafe { from_raw_parts_mut(desk, DESK) };
    let mut to = Writer::new(desk);
    write(&mut to);
    let mut answer = Call::Ask.number() as usize;
    // SAFETY: the firmware changes nothing but the desk and this register.
    unsafe { asm!("svc 0", inout("r0") answer, in("r1") to.length()) };
    desk.get(..answer).unwrap_or_default()
}
