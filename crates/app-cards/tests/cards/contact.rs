// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_calls::{KeyUse, ROW, Reader, Writer};
use oxiflipper_ibutton::{Model, Speed};
use oxiflipper_kit::{Ban, Missing, Part, Refusal, WireTalk};
use oxiflipper_sandbox::Drivers as _;
use oxiflipper_signal::Pulse;

use crate::room::{Room, Thing, key, number, number_of, pieces};

/// The answer is as it crosses.
pub fn does(room: &mut Room, work: KeyUse<'static>) -> Result<Vec<u8>, Refusal> {
    room.call(async move |hand| {
        let mut answer = [0; ROW + 2];
        let mut to = Writer::new(&mut answer);
        hand.contact_key(work, &mut to).await?;
        let length = to.finish().expect("it fits");
        Ok(answer[..length].to_vec())
    })
}

pub fn be(room: &mut Room, number: [u8; 8], memory: &'static [u8]) -> Result<(), Refusal> {
    pieces(memory).try_for_each(|piece| does(room, KeyUse::Be { number, piece }).map(|_| ()))
}

const TALK: KeyUse<'static> =
    KeyUse::Talk { how: WireTalk { speed: Speed::Regular, has_reset: true, pause: 0 }, write: &[0x33], read: 8 };

/// The app hears what talks by itself, and asks what waits to be asked, in any order.
#[test]
fn a_key_is_heard_and_asked() {
    let mut room = Room::new();
    assert_eq!(does(&mut room, TALK), Err(Refusal::NotAllowed(Ban::Key)), "it does not listen yet");
    does(&mut room, KeyUse::Listen).expect("it is free");
    room.wait(10);
    assert_eq!(does(&mut room, TALK), Err(Refusal::Missing(Missing::Chip)));
    let pulses = [Pulse::high(83), Pulse::low(41), Pulse::high(41)];
    room.things.touch.held().ear.borrow().give(pulses);
    room.wait(20);
    assert_eq!(room.pulses(), pulses.map(Some));

    room.things.touch.hold(Thing::Key(key(number(1), &[])));
    assert_eq!(does(&mut room, TALK), Ok(number(1).to_vec()));
    room.cards.lock(true);
    assert_eq!(does(&mut room, TALK), Err(Refusal::NotAllowed(Ban::Locked)));
    room.cards.lock(false);
    assert_eq!(does(&mut room, TALK), Ok(number(1).to_vec()));
    room.call(async |hand| hand.stop(Part::ContactKey).await);
    assert!(room.is_at_rest());
}

#[test]
fn it_is_a_key_and_keeps_what_a_reader_writes() {
    let mut room = Room::new();
    let of_memory = number_of(Model::Ds1992, 3);
    assert_eq!(be(&mut room, number(3), &[1]), Err(Refusal::NotPossible), "it has no memory");
    be(&mut room, of_memory, &[7; 100]).expect("it is free");
    room.wait(1000);
    assert_eq!(room.news(), [""; 0]);
    room.things.touch.ask();
    room.wait(1000);
    assert_eq!(room.news(), ["Served(ContactKey)"]);
    assert_eq!(room.things.touch.held().got.take(), [of_memory]);
    let memory = |at| KeyUse::Memory { at, read: 64 };
    assert!(matches!(does(&mut room, memory(0)), Err(Refusal::InUse(_))), "it changes meanwhile");
    room.call(async |hand| hand.stop(Part::ContactKey).await);
    assert!(room.is_at_rest());
    let answers = [0, 64, 128].map(|at| does(&mut room, memory(at)).expect("it was one"));
    let read: Vec<u8> =
        answers.iter().flat_map(|answer| Reader::new(answer).take::<&[u8]>().expect("bytes")).copied().collect();
    assert_eq!(read, [[7; 100].as_slice(), &[0; 28]].concat());
}
