// SPDX-License-Identifier: GPL-3.0-only

mod antenna;
mod contact;
mod room;
mod wire;

use oxiflipper_calls::{KeyUse, RfidUse, WireUse};
use oxiflipper_kit::{By, Lasts, Leaves, Part, Pin, Refusal};
use oxiflipper_sandbox::Drivers as _;

use room::{Does, Room, give, number, pair, tag};

/// Whoever waits for the antenna gets it at once, whatever the app does with it, and the app hears it.
#[test]
fn somebody_else_who_waits_gets_it() {
    fn rfid(work: RfidUse<'static>) -> impl Fn(&mut Room) -> Part {
        move |room| {
            room.things.air.hold(Some(tag(1)));
            room.call(async move |hand| hand.rfid(work).await).expect("it is free");
            Part::Rfid
        }
    }
    fn key(work: KeyUse<'static>) -> impl Fn(&mut Room) -> Part {
        move |room| {
            room.call(async move |hand| hand.contact_key(work).await).expect("it is free");
            Part::ContactKey
        }
    }
    let field = oxiflipper_kit::rfid::Demodulation::Ask.field();
    let is_chip = |room: &mut Room| {
        room.call(async |hand| wire::does(hand, wire::chip(Pin::A4)).await).expect("it is free");
        Part::OneWire
    };
    let uses: [&dyn Fn(&mut Room) -> Part; 8] = [
        &rfid(RfidUse::Read),
        &rfid(RfidUse::Listen(field)),
        &rfid(RfidUse::Record { file: "a.ask.raw", field }),
        &rfid(RfidUse::Be(tag(1))),
        &rfid(RfidUse::Write(tag(2))),
        &key(KeyUse::Read),
        &key(KeyUse::Be(contact::role(number(1)))),
        &is_chip,
    ];
    for (at, begin) in uses.into_iter().enumerate() {
        for steps in [0, 300, 2500] {
            let mut room = Room::new();
            let part = begin(&mut room);
            room.wait(steps);
            assert!(!room.things.is_bench_free(), "use {at}");
            room.news();
            room.things.want_bench(true);
            // A recording takes the time that the SD card needs, and no other one waits for anything.
            room.wait(0);
            assert!(room.is_at_rest(), "use {at} after {steps} ms");
            assert_eq!(room.news(), [format!("Lost({part:?}, {:?})", Refusal::InUse(By::Other))], "use {at}");
            let again = room.call(async |hand| hand.rfid(RfidUse::Read).await);
            assert_eq!(again, Err(Refusal::InUse(By::Other)));
            room.things.want_bench(false);
            begin(&mut room);
        }
    }
}

/// The app can be over at any point, also while it gives pulses.
#[test]
fn nothing_is_left_when_the_app_is_over() {
    let pulses: Vec<_> = (0..500).flat_map(|_| pair(256, 256)).collect();
    for steps in 0..60 {
        for work in [
            RfidUse::Read,
            RfidUse::Be(tag(1)),
            RfidUse::Record { file: "a.ask.raw", field: oxiflipper_kit::rfid::Demodulation::Ask.field() },
        ] {
            let mut room = Room::new();
            room.things.air.set_reader(Some(125_000));
            room.cut(steps, async move |hand| hand.rfid(work).await.expect("it is free"));
            assert!(room.is_at_rest(), "{work:?} after {steps}");
        }
        let mut room = Room::new();
        room.things.air.set_reader(Some(125_000));
        let pulses = pulses.clone();
        room.cut(steps, async move |hand| {
            let lasts = Lasts::UntilStopped;
            let given = give(hand, &pulses, |pulses, goes_on| RfidUse::BePulses { pulses, lasts, goes_on });
            given.await.expect("it is free");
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
    room.things.air.hold(Some(tag(1)));
    room.call(async |hand| hand.rfid(RfidUse::Read).await).expect("it is free");
    room.wait(2000);
    assert_eq!(room.news().len(), 1);
    room.call(async |hand| hand.rfid(RfidUse::Be(tag(2))).await).expect("it is its own");
    room.wait(100);
    assert_eq!(room.things.air.does(), Does::Loads);

    room.cards.lock(true);
    room.wait(0);
    assert_eq!(room.things.air.does(), Does::Rests);
    assert_eq!(room.news(), ["Ended(Rfid, Stopped)"]);
    room.things.air.hold(Some(tag(3)));
    room.wait(5000);
    assert_eq!((room.things.air.does(), room.news()), (Does::Rests, vec![]));

    room.cards.lock(false);
    room.wait(3000);
    assert_eq!(room.news(), [format!("Tag({:?})", tag(3))]);
}

#[test]
fn it_ends_as_long_as_it_lasts() {
    let pulses = [pair(256, 256), pair(512, 512)].concat();
    let be = |room: &mut Room, lasts| {
        let pulses = pulses.clone();
        room.call(async move |hand| {
            give(hand, &pulses, |pulses, goes_on| RfidUse::BePulses { pulses, lasts, goes_on }).await
        })
        .expect("it is free");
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
    room.call(async |hand| hand.rfid(RfidUse::Read).await).expect("it is free");
    let used = Err(Refusal::InUse(By::App(Part::Rfid)));
    assert_eq!(room.call(async |hand| hand.contact_key(KeyUse::Read).await), used);
    room.call(async |hand| hand.stop(Part::Rfid).await);
    assert!(room.is_at_rest());
    room.call(async |hand| hand.contact_key(KeyUse::Read).await).expect("it is free now");
}
