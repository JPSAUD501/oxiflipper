// SPDX-License-Identifier: GPL-3.0-only

//! What an app from the card may do with the cards of 125 kHz, the keys that are held to a reader and the chips on one
//! wire.

use oxiflipper_calls::{Commands, KeyUse, Piece, Request, Rest, RfidUse, WireUse};
use oxiflipper_kit::{
    Ban, Lasts, OnCoil, Part, Pin, Refusal, Right, Rights, Which, WireTalk,
    rfid::{
        Card, Demodulation, Protocol, Waves,
        t5577::{Page, write_block},
        waves,
    },
    signal::{Carrier, Pulse},
};

use super::{
    driver::{Asked, asked},
    *,
};

const RIGHTS: Rights = Rights::NONE.with(Right::Card).with(Right::Pins);
const NO_KEY: Result<(), Refusal> = Err(Refusal::NotAllowed(Ban::Key));
const NO: Result<(), Refusal> = Err(Refusal::NotPossible);
const ASK: OnCoil = OnCoil::Ask(Demodulation::Ask.field());

fn rfid(ask: RfidUse<'_>, answer: Result<(), Refusal>) -> Asked {
    asked(Request::Rfid(Rest::FOLLOWS), ask, answer)
}

fn key(ask: KeyUse<'_>, answer: Result<(), Refusal>) -> Asked {
    asked(Request::ContactKey(Rest::FOLLOWS), ask, answer)
}

fn wire(ask: WireUse<'_>, answer: Result<(), Refusal>) -> Asked {
    asked(Request::OneWire(Rest::FOLLOWS), ask, answer)
}

/// Asks for all of this with each event, on a picture where OK does this, and gives what got to the driver.
fn play(room: &Room, action: Action<'static>, events: Vec<(Event<'static>, Vec<Asked>)>) -> Vec<String> {
    driver::play(room, RIGHTS, RIGHTS, action, events)
}

/// The gaps in two pieces, as they cross.
fn gaps(pulses: impl IntoIterator<Item = Pulse>, answers: [Result<(), Refusal>; 2]) -> [Asked; 2] {
    let all: Vec<u8> = waves(pulses).flat_map(Waves::to_bytes).collect();
    let (first, last) = all.split_at(all.len() / 2 / Waves::SIZE * Waves::SIZE);
    let piece = |bytes, is_first| RfidUse::Send { how: ASK, piece: Piece { bytes, is_first, is_last: !is_first } };
    [rfid(piece(first, true), answers[0]), rfid(piece(last, false), answers[1])]
}

/// What is locked can never be written again. The firmware knows it by its gaps, however the app calls it.
#[test]
fn a_lock_takes_a_key_each_time_that_says_that_it_is_for_ever() {
    let card = Card::new(Protocol::Em4100, &[1; 5]).expect("it has five bytes");
    let write = || gaps(card.t5577().and_then(|image| image.write(None, None)).expect("it has one"), [Ok(()); 2]);
    let lock = |answers| gaps(write_block(Page::First, 3, 7, true, None).expect("there is one"), answers);
    // The last of 32 words is the one that protects.
    let protect = |answers| {
        let bits = (0..50).map(|at| 0b01100_u64 << 45 >> (49 - at) & 1 == 1);
        gaps(em4305_command(bits), answers)
    };
    let (no, yes) = ([Ok(()), NO_KEY], [Ok(()); 2]);
    let mut keep = [0; 8];
    let length = super::write(&mut keep, |to| to.put(Request::KeepSending(Part::Rfid)));
    let keep = (keep[..length].to_vec(), Ok(()));
    let events = vec![
        (OK, [vec![keep], lock(no).to_vec(), protect(no).to_vec()].concat()),
        (Event::Wake, [write(), lock(no)].concat()),
    ];
    let done = play(&Room::new(), Action::press("Write").sends(), events);
    assert_eq!(done.len(), 6, "only the first pieces, which are nothing, and what writes: {done:?}");
    for lock in [&lock as &dyn Fn(_) -> _, &protect] {
        let events = vec![(OK, [lock(yes), lock([NO_KEY; 2])].concat()), (Event::Wake, lock([NO_KEY; 2]).to_vec())];
        assert_eq!(play(&Room::new(), Action::press("Lock").sends().commits(), events).len(), 2);
    }
}

/// A command of an EM4305 as its data sheet has it: a one is a time without a gap.
fn em4305_command(bits: impl Iterator<Item = bool>) -> Vec<Pulse> {
    let mut pulses = vec![Pulse::low(55 * 8)];
    let mut on = 18 * 8;
    for bit in bits {
        if bit {
            on += 32 * 8;
        } else {
            pulses.extend([Pulse::high(on), Pulse::low(18 * 8)]);
            on = 18 * 8;
        }
    }
    pulses.push(Pulse::high(5000));
    pulses
}

/// To look at a key takes the right for it, and to change it a key that sends, whatever the bytes are cut into.
#[test]
fn what_changes_a_contact_key_takes_a_key_of_the_person() {
    let talk = |has_reset, write, read, answer| {
        key(KeyUse::Talk { how: WireTalk { has_reset, ..WireTalk::default() }, write, read }, answer)
    };
    let looks = || {
        vec![
            talk(true, &[0x33], 8, Ok(())),
            talk(false, &[0xF0, 0, 0], 32, Ok(())),
            talk(true, &[0xCC, 0xAA], 3, Ok(())),
        ]
    };
    let changes = |answer| vec![talk(true, &[0xCC], 0, Ok(())), talk(false, &[0x0F], 0, answer)];
    let events = vec![
        (Event::Wake, [looks(), changes(NO_KEY)].concat()),
        (OK, [looks(), changes(Ok(())), vec![talk(true, &[0xD1], 0, NO_KEY)]].concat()),
    ];
    assert_eq!(play(&Room::new(), Action::press("Write").sends(), events).len(), 9);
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
fn what_no_coil_and_no_chip_takes_never_gets_to_the_driver() {
    let talk = |how, read| wire(WireUse::Talk { how, write: &[], read }, NO);
    let send = |how, bytes| rfid(RfidUse::Send { how, piece: Piece { bytes, is_first: true, is_last: true } }, NO);
    let field = |frequency, duty| Carrier { frequency, duty };
    let impossible = vec![
        send(OnCoil::Ask(field(13_560_000, 500_000)), &[]),
        send(OnCoil::Load(Lasts::Once), &[0; 7]),
        rfid(RfidUse::Listen(field(125_000, 1_000_000)), NO),
        key(KeyUse::Talk { how: WireTalk { pause: u32::MAX, ..WireTalk::default() }, write: &[], read: 1 }, NO),
        key(KeyUse::Memory { at: 0, read: u16::MAX }, NO),
        talk(WireTalk::default(), u16::MAX),
        talk(WireTalk { pause: u32::MAX, ..WireTalk::default() }, 1),
    ];
    let next = wire(WireUse::Next { which: Which::All, after: None }, Ok(()));
    let events = vec![(OK, impossible.into_iter().chain([next]).collect())];
    assert_eq!(play(&Room::new(), Action::press("Lock").sends().commits(), events).len(), 1);
}
