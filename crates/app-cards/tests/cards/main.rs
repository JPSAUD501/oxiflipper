// SPDX-License-Identifier: GPL-3.0-only

mod antenna;
mod contact;
mod library;
mod room;
mod wire;

use oxiflipper_calls::{KeyUse, RfidUse, WireUse};
use oxiflipper_kit::{By, Lasts, Leaves, OnCoil, Part, Pin, Refusal, rfid::Demodulation};
use oxiflipper_sandbox::Drivers as _;

use room::{Does, Room, be, give, number, pair, tag};

const LISTEN: RfidUse<'static> = RfidUse::Listen(Demodulation::Ask.field());

/// Whoever waits for the antenna gets it at once, whatever the app does with it, and the app hears it.
#[test]
fn somebody_else_who_waits_gets_it() {
    let rfid = |work| {
        move |room: &mut Room| {
            room.things.air.hold(Some(tag(1)));
            room.call(async move |hand| hand.rfid(work).await).expect("it is free");
            Part::Rfid
        }
    };
    let is_card = |room: &mut Room| {
        room.call(async |hand| be(hand, tag(1)).await).expect("it is free");
        Part::Rfid
    };
    let asks = |room: &mut Room| {
        let ask = OnCoil::Ask(Demodulation::Ask.field());
        room.call(async move |hand| give(hand, ask, &pair(300, 200).repeat(900)).await).expect("it is free");
        Part::Rfid
    };
    let hears_keys = |room: &mut Room| {
        contact::does(room, KeyUse::Listen).expect("it is free");
        Part::ContactKey
    };
    let is_key = |room: &mut Room| {
        contact::be(room, number(1), &[]).expect("it is free");
        Part::ContactKey
    };
    let is_chip = |room: &mut Room| {
        room.call(async |hand| wire::does(hand, wire::chip(Pin::A4)).await).expect("it is free");
        Part::OneWire
    };
    let (listens, feels) = (rfid(LISTEN), rfid(RfidUse::WatchField));
    let uses: [&dyn Fn(&mut Room) -> Part; 7] = [&listens, &feels, &is_card, &asks, &hears_keys, &is_key, &is_chip];
    for (at, begin) in uses.into_iter().enumerate() {
        for steps in [0, 300, 2500] {
            let mut room = Room::new();
            let part = begin(&mut room);
            room.wait(steps);
            assert!(!room.things.is_bench_free(), "use {at}");
            room.news();
            room.things.want_bench(true);
            room.wait(0);
            assert!(room.is_at_rest(), "use {at} after {steps} ms");
            assert_eq!(room.news(), [format!("Lost({part:?}, {:?})", Refusal::InUse(By::Other))], "use {at}");
            let again = room.call(async |hand| hand.rfid(LISTEN).await);
            assert_eq!(again, Err(Refusal::InUse(By::Other)));
            room.things.want_bench(false);
            begin(&mut room);
        }
    }
}

/// The app can be over at any point, also while it gives pulses.
#[test]
fn nothing_is_left_when_the_app_is_over() {
    let pulses: Vec<_> = (0..500).flat_map(|at| pair(256, 256 + at)).collect();
    for steps in 0..60 {
        for work in [LISTEN, RfidUse::WatchField] {
            let mut room = Room::new();
            room.cut(steps, async move |hand| hand.rfid(work).await.expect("it is free"));
            assert!(room.is_at_rest(), "{work:?} after {steps}");
        }
        let mut room = Room::new();
        room.things.air.set_reader(Some(125_000));
        let pulses = pulses.clone();
        room.cut(steps, async move |hand| {
            give(hand, OnCoil::Load(Lasts::UntilStopped), &pulses).await.expect("it is free");
        });
        assert!(room.is_at_rest(), "pulses after {steps}");
        for pin in [Pin::A4, Pin::W1] {
            let mut room = Room::new();
            room.cut(steps, async move |hand| {
                wire::does(hand, WireUse::Open(pin)).await.expect("it is free");
                wire::does(hand, wire::chip(pin)).await.expect("it is free");
            });
            assert!(room.is_at_rest(), "{pin:?} after {steps}");
        }
    }
}

/// Under the lock nothing goes out, and what only listens is there again after it.
#[test]
fn the_lock_ends_what_a_key_began() {
    let mut room = Room::new();
    room.call(async |hand| hand.rfid(LISTEN).await).expect("it is free");
    room.things.air.give(pair(200, 300).map(Some));
    room.wait(10);
    assert_eq!(room.pulses().len(), 2);
    room.call(async |hand| be(hand, tag(2)).await).expect("it is its own");
    room.wait(100);
    assert_eq!(room.things.air.does(), Does::Loads);

    room.cards.lock(true);
    room.wait(0);
    assert_eq!(room.things.air.does(), Does::Rests);
    assert_eq!(room.news(), ["Ended(Rfid, Stopped)"]);
    room.things.air.give(pair(200, 300).map(Some));
    room.wait(1000);
    assert_eq!((room.things.air.does(), room.pulses()), (Does::Rests, vec![]));

    room.cards.lock(false);
    room.wait(10);
    // It is told that it heard nothing for a while.
    assert_eq!(room.pulses().first(), Some(&None));
    assert_eq!(room.things.air.does(), Does::Listens(Demodulation::Ask.field()));
}

#[test]
fn it_ends_as_long_as_it_lasts() {
    let pulses = [pair(256, 256), pair(512, 512)].concat();
    let be = |room: &mut Room, lasts| {
        let pulses = pulses.clone();
        room.call(async move |hand| give(hand, OnCoil::Load(lasts), &pulses).await).expect("it is free");
        room.wait(200);
    };
    let mut room = Room::new();
    room.things.air.set_reader(Some(125_000));

    be(&mut room, Lasts::WhileHeld);
    assert_eq!(room.cards.sending(), Some(Lasts::WhileHeld));
    room.cards.key_up();
    room.wait(0);
    assert!(room.is_at_rest());
    assert_eq!(room.news(), ["Ended(Rfid, Whole)"]);

    be(&mut room, Lasts::UntilStopped);
    room.cards.key_up();
    room.wait(0);
    assert_eq!(room.things.air.does(), Does::Loads);
    room.cards.leave(Leaves::Back);
    room.wait(0);
    assert!(room.is_at_rest());
    assert_eq!(room.news(), ["Ended(Rfid, Stopped)"]);

    be(&mut room, Lasts::Times(3));
    assert_eq!(room.things.air.out(), pulses.repeat(3));
    assert!(room.is_at_rest());
    assert_eq!(room.news(), ["Ended(Rfid, Whole)"]);
}

#[test]
fn one_part_of_the_app_has_it_at_a_time() {
    let mut room = Room::new();
    room.call(async |hand| hand.rfid(LISTEN).await).expect("it is free");
    assert_eq!(contact::does(&mut room, KeyUse::Listen), Err(Refusal::InUse(By::App(Part::Rfid))));
    room.call(async |hand| hand.stop(Part::Rfid).await);
    assert!(room.is_at_rest());
    contact::does(&mut room, KeyUse::Listen).expect("it is free now");
}
