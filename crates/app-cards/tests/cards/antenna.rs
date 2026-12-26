// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_calls::RfidUse;
use oxiflipper_kit::{Lasts, Leaves, Refusal, rfid::Demodulation};
use oxiflipper_rfid::{RawReader, Wave};
use oxiflipper_sandbox::Drivers as _;
use oxiflipper_signal::{Level, Pulse};

use crate::room::{Does, Given, Room, pair, tag};

const FILE: &str = "a.ask.raw";

fn does(room: &mut Room, work: RfidUse<'static>, pulses: &[Pulse]) -> Result<(), Refusal> {
    let mut given = Given::new(pulses);
    room.call(async move |hand| hand.rfid(work, &mut given).await)
}

#[test]
fn a_card_is_told_once_while_it_stays() {
    let mut room = Room::new();
    does(&mut room, RfidUse::Read, &[]).expect("it is free");
    room.things.air.hold(Some(tag(1)));
    room.wait(20_000);
    let is_there = format!("Tag({:?})", tag(1));
    assert_eq!(room.news(), std::slice::from_ref(&is_there));

    // It is a card for a while, and the other one never left.
    does(&mut room, RfidUse::Be(tag(2)), &[]).expect("it has it");
    room.wait(10_000);
    room.cards.leave(Leaves::Back);
    room.wait(3000);
    assert_eq!(room.news(), ["Ended(Rfid, Stopped)"]);

    room.things.air.hold(None);
    room.wait(1000);
    assert_eq!(room.news(), [""; 0]);
    room.wait(9000);
    assert_eq!(room.news(), ["Gone(Rfid)"]);
    room.things.air.hold(Some(tag(1)));
    room.wait(10_000);
    assert_eq!(room.news(), [is_there]);
}

#[test]
fn a_blank_is_tried_until_it_is_the_card() {
    let mut room = Room::new();
    let (old, new) = (tag(1), tag(2));
    does(&mut room, RfidUse::Write(new), &[]).expect("it is free");
    room.wait(8000);
    let news = room.news();
    assert!(!news.is_empty() && news.iter().all(|news| news == "Tried(Rfid, Nothing)"), "{news:?}");

    let gaps = new.em4305().expect("it has room for it").write();
    room.things.air.hold(Some(old));
    room.wait(1500);
    assert!(room.news().iter().any(|news| news == "Tried(Rfid, Other)"));
    room.things.air.hold_blank(gaps, new);
    room.wait(5000);
    assert_eq!(room.news().last().map(String::as_str), Some("Ended(Rfid, Whole)"));
    assert!(room.is_at_rest());
}

#[test]
fn what_is_lost_is_told_where_it_was() {
    let mut room = Room::new();
    let pulses = |from: u32| (from..from + 150).flat_map(|at| pair(at, 1000 + at)).map(Some);
    let given: Vec<_> = pulses(1).chain([None]).chain(pulses(500)).collect();
    does(&mut room, RfidUse::Listen(Demodulation::Ask.field()), &[]).expect("it is free");
    room.set_slow(true);
    room.things.air.give(given.iter().copied());
    room.wait(1000);
    assert!(room.things.air.has_given(), "the driver keeps what the app has no time for");
    room.set_slow(false);
    room.wait(1000);
    assert_eq!(room.pulses(), given);
}

/// All that was heard is in the file, before the lock and after it, and it says so where it was not all.
#[test]
fn a_recording_goes_on_after_the_lock() {
    let mut room = Room::new();
    let waves = |from: u32| (from..from + 3000).map(|at| pair(100 + at % 400, 200 + at % 300));
    does(&mut room, RfidUse::Record { file: FILE, field: Demodulation::Ask.field() }, &[]).expect("it is free");
    room.wait(1000);
    for part in waves(0).collect::<Vec<_>>().chunks(300) {
        room.things.air.give(part.concat().into_iter().map(Some));
        room.wait(50);
    }
    room.cards.lock(true);
    room.wait(1000);
    let first = read(&room);
    assert_eq!(first, waves(0).map(wave).collect::<Vec<_>>());

    room.cards.lock(false);
    room.wait(1000);
    for part in waves(5000).collect::<Vec<_>>().chunks(300) {
        room.things.air.give(part.concat().into_iter().map(Some));
        room.wait(50);
    }
    assert_eq!((room.news(), room.pulses()), (vec![], vec![None]));
    room.call(async |hand| hand.stop(oxiflipper_kit::Part::Rfid).await);
    assert!(room.is_at_rest());
    assert_eq!(read(&room), waves(0).chain(waves(5000)).map(wave).collect::<Vec<_>>());

    // It is a card again, when a reader comes.
    does(&mut room, RfidUse::Play { file: FILE, lasts: Lasts::Times(2) }, &[]).expect("it is free");
    room.wait(1000);
    assert_eq!((room.things.air.does(), room.things.air.out()), (Does::Loads, vec![]));
    room.things.air.set_reader(Some(125_000));
    room.wait(20_000);
    assert_eq!(room.news(), ["Ended(Rfid, Whole)"]);
    let once = waves(0).chain(waves(5000)).flatten();
    assert!(room.things.air.out().into_iter().eq(once.clone().chain(once)));
    assert!(room.is_at_rest());
}

#[test]
fn a_recording_ends_where_the_sd_card_does() {
    let mut room = Room::new();
    does(&mut room, RfidUse::Record { file: FILE, field: Demodulation::Ask.field() }, &[]).expect("it is free");
    room.wait(1000);
    room.things.device.card.pull_out();
    room.things.air.give((0..2000).flat_map(|_| pair(200, 200)).map(Some));
    room.wait(1000);
    let news = room.news();
    assert!(matches!(&news[..], [lost] if lost.starts_with("Lost(Rfid, File(")), "{news:?}");
    assert!(room.is_at_rest());
}

/// Nothing goes out before all of it is there, and a coil without a wave gets no current that never ends.
#[test]
fn the_pulses_of_an_app_are_looked_at_first() {
    let mut room = Room::new();
    let sends = |count, lasts| RfidUse::SendPulses { count, lasts };
    let good = [pair(300, 700), pair(400, 600)].concat();
    does(&mut room, sends(4, Lasts::Times(2)), &good).expect("it is free");
    room.wait(100);
    assert_eq!(room.things.air.out(), good.repeat(2));
    assert_eq!(room.news(), ["Ended(Rfid, Whole)"]);

    let always_on = [Pulse::new(Level::High, 100)];
    // Each is short, and the last of a round goes on in the first of the next one.
    let over_the_end = [Pulse::high(3000), Pulse::low(9000), Pulse::high(3000)];
    let too_much = pair(4000, 1000);
    let nothing = [Pulse::low(0); 4];
    for pulses in [&always_on[..], &over_the_end, &too_much, &nothing] {
        let count = pulses.len() as u16;
        assert_eq!(does(&mut room, sends(count, Lasts::UntilStopped), pulses), Err(Refusal::NotPossible));
        assert!(room.is_at_rest());
    }
    let works = RfidUse::BePulses { count: 4, lasts: Lasts::UntilStopped };
    assert_eq!(does(&mut room, works, &nothing), Err(Refusal::NotPossible));
    room.wait(100);
    assert_eq!(room.things.air.out(), good.repeat(2));

    // The app was over before it gave all of them.
    does(&mut room, works, &good[..2]).expect("nobody is there who could hear it");
    room.wait(100);
    assert!(room.is_at_rest());
}

fn wave([high, low]: [Pulse; 2]) -> Wave {
    Wave { high: high.length(), period: high.length() + low.length() }
}

fn read(room: &Room) -> Vec<Wave> {
    let mut reader = RawReader::new();
    let bytes = room.things.device.card.file(FILE).expect("it is there");
    let waves = bytes.into_iter().filter_map(|byte| reader.feed(byte).expect("it is a recording")).collect();
    reader.finish().expect("it is whole");
    waves
}
