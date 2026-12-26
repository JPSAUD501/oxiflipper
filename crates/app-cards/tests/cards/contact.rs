// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_calls::KeyUse;
use oxiflipper_ibutton::Model;
use oxiflipper_kit::{ContactKey, KeyRole, Part, Refusal};
use oxiflipper_sandbox::Drivers as _;

use crate::room::{Room, Thing, key, number, number_of};

const FILE: &str = "a.ibtn";

pub fn role(number: [u8; 8]) -> KeyRole<'static> {
    KeyRole::Key(ContactKey::Dallas(number))
}

fn does(room: &mut Room, work: KeyUse<'static>) -> Result<(), Refusal> {
    room.call(async move |hand| hand.contact_key(work).await)
}

/// A finger holds it, so it is away now and then.
#[test]
fn a_key_is_told_once_while_it_is_held() {
    let mut room = Room::new();
    let is_there = |number| format!("ContactKey(Dallas({number:?}))");
    does(&mut room, KeyUse::Read).expect("it is free");
    for _ in 0..5 {
        room.things.touch.hold(Thing::Key(key(number(1), &[])));
        room.wait(1000);
        room.things.touch.hold(Thing::Nothing);
        room.wait(700);
    }
    assert_eq!(room.news(), [is_there(number(1))]);
    room.wait(2000);
    assert_eq!(room.news(), ["Gone(ContactKey)"]);
    room.things.touch.hold(Thing::Key(key(number(2), &[])));
    room.wait(1000);
    assert_eq!(room.news(), [is_there(number(2))]);
}

/// With its memory, from the pins to a file and to the pins again.
#[test]
fn a_key_that_was_read_is_kept_whole() {
    let mut room = Room::new();
    let number = number_of(Model::Ds1992, 7);
    let memory: Vec<u8> = (0..128).collect();
    room.things.touch.hold(Thing::Key(key(number, &memory)));
    does(&mut room, KeyUse::Read).expect("it is free");
    room.wait(5000);
    assert_eq!(room.news().len(), 1);
    does(&mut room, KeyUse::Save(FILE)).expect("it was read");
    room.wait(1000);
    assert_eq!(room.news(), [""; 0], "it is still there");
    let bytes = room.things.device.card.file(FILE).expect("it was saved");
    let text = String::from_utf8(bytes).expect("it is a text");
    assert!(text.contains("DS1992") && text.contains("70 71 72 73"), "{text}");

    // Another one that has the number is made the same.
    room.things.touch.hold(Thing::Key(key(number, &[])));
    does(&mut room, KeyUse::Write(KeyRole::File(FILE))).expect("it has it");
    room.wait(20_000);
    let news = room.news();
    assert_eq!(news.last().map(String::as_str), Some("Ended(ContactKey, Whole)"), "{news:?}");
    match &*room.things.touch.held().thing.borrow() {
        Thing::Key(key) => assert_eq!(key.memory(), memory),
        Thing::Nothing => panic!("it is held"),
    }
}

#[test]
fn a_key_with_a_memory_of_its_own_is_left_as_it_is() {
    let mut room = Room::new();
    does(&mut room, KeyUse::Write(role(number(1)))).expect("it is free");
    room.wait(3000);
    assert_eq!(room.news(), ["Tried(ContactKey, Nothing)"]);
    room.things.touch.hold(Thing::Key(key(number_of(Model::Ds1992, 7), &[])));
    room.wait(3000);
    assert_eq!(room.news(), ["Tried(ContactKey, Other)"]);
    room.things.touch.hold(Thing::Key(key(number(1), &[])));
    room.wait(3000);
    assert_eq!(room.news(), ["Ended(ContactKey, Whole)"]);
    assert!(room.is_at_rest());
}

#[test]
fn it_tells_when_somebody_took_the_number() {
    let mut room = Room::new();
    does(&mut room, KeyUse::Be(role(number(3)))).expect("it is free");
    room.wait(1000);
    assert_eq!(room.news(), [""; 0]);
    room.things.touch.ask();
    room.wait(1000);
    assert_eq!(room.news(), ["Served(ContactKey)"]);
    assert_eq!(room.things.touch.held().got.take(), [number(3)]);
    room.call(async |hand| hand.stop(Part::ContactKey).await);
    assert!(room.is_at_rest());
}
