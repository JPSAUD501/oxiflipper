// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_app_cards::Hand;
use oxiflipper_calls::{Piece, RfidUse};
use oxiflipper_kit::{
    Lasts, OnCoil, Part, Refusal, WAVES,
    rfid::{Demodulation, Waves},
};
use oxiflipper_sandbox::Drivers as _;
use oxiflipper_signal::{Level, Pulse};

use crate::room::{Does, Room, Things, give, pair, pieces};

const FIELD: OnCoil = OnCoil::Ask(Demodulation::Ask.field());

fn does(room: &mut Room, work: RfidUse<'static>) -> Result<(), Refusal> {
    room.call(async move |hand| hand.rfid(work).await)
}

fn sends(room: &mut Room, lasts: Lasts, pulses: &[Pulse]) -> Result<(), Refusal> {
    let pulses = pulses.to_vec();
    room.call(async move |hand| give(hand, OnCoil::Bare(lasts), &pulses).await)
}

#[test]
fn what_is_lost_is_told_where_it_was() {
    let mut room = Room::new();
    let pulses = |from: u32| (from..from + 150).flat_map(|at| pair(at, 1000 + at)).map(Some);
    let given: Vec<_> = pulses(1).chain([None]).chain(pulses(500)).collect();
    does(&mut room, RfidUse::Listen(Demodulation::Ask.field())).expect("it is free");
    room.set_slow(true);
    room.things.air.give(given.iter().copied());
    room.wait(1000);
    assert!(room.things.air.has_given(), "the driver keeps what the app has no time for");
    room.set_slow(false);
    room.wait(1000);
    assert_eq!(room.pulses(), given);
}

/// Nothing goes out before all of it is there, and a coil without a wave gets no current that never ends.
#[test]
fn the_pulses_of_an_app_are_looked_at_first() {
    let mut room = Room::new();
    let good = [pair(300, 700), pair(400, 600)].concat();
    sends(&mut room, Lasts::Times(2), &good).expect("it is free");
    room.wait(100);
    assert_eq!(room.things.air.out(), good.repeat(2));
    assert_eq!(room.news(), ["Ended(Rfid, Whole)"]);

    let always_on = [Pulse::new(Level::High, 100)];
    // Each is short, and the last of a round goes on in the first of the next one.
    let over_the_end = [Pulse::high(3000), Pulse::low(9000), Pulse::high(3000)];
    let too_much = pair(4000, 1000);
    let nothing = [Pulse::low(0); 4];
    for pulses in [&always_on[..], &over_the_end, &too_much, &nothing] {
        assert_eq!(sends(&mut room, Lasts::UntilStopped, pulses), Err(Refusal::NotPossible));
        assert!(room.is_at_rest());
    }
    for nothing in [&nothing[..], &always_on] {
        let pulses = nothing.to_vec();
        let load = OnCoil::Load(Lasts::UntilStopped);
        assert_eq!(room.call(async move |hand| give(hand, load, &pulses).await), Err(Refusal::NotPossible));
    }
    let too_many = Waves::once(300, 700).to_bytes().repeat(WAVES + 1);
    let sent = room.call(async move |hand| {
        for piece in pieces(&too_many) {
            hand.rfid(RfidUse::Send { how: OnCoil::Bare(Lasts::Once), piece }).await?;
        }
        Ok(())
    });
    assert_eq!(sent, Err(Refusal::NotPossible));
    room.wait(100);
    assert_eq!(room.things.air.out(), good.repeat(2));
    assert!(room.is_at_rest());
}

/// What an app sent before goes on until there are new pulses, and ends for them, also when the app never gives them all.
#[test]
fn a_piece_that_no_other_one_follows_is_nothing() {
    let mut room = Room::new();
    let piece = async move |hand: &mut Hand<'_, '_, Things>| {
        let bytes = &Waves::once(300, 700).to_bytes();
        let piece = Piece { bytes, is_first: true, is_last: false };
        hand.rfid(RfidUse::Send { how: OnCoil::Bare(Lasts::Once), piece }).await
    };
    room.call(async |hand| give(hand, FIELD, &[]).await).expect("it is free");
    room.call(piece).expect("it is its own");
    room.wait(100);
    assert_eq!((room.things.air.does(), room.news()), (Does::Rests, vec![]));

    does(&mut room, RfidUse::Listen(Demodulation::Ask.field())).expect("it is its own");
    room.wait(100);
    assert_eq!(room.news(), ["Ended(Rfid, Stopped)"]);
    room.call(piece).expect("it is its own");
    let rest = Piece { bytes: &[1, 0, 1, 0, 1, 0], is_first: false, is_last: true };
    let other = RfidUse::Send { how: FIELD, piece: rest };
    assert_eq!(does(&mut room, other), Err(Refusal::NotPossible), "it belongs to nothing");
    room.call(async |hand| hand.stop(Part::Rfid).await);
    room.wait(100);
    assert!(room.is_at_rest());
    assert_eq!((room.news(), room.things.air.out()), (vec![], vec![]));
}

/// What a command of an app says begins only once the field is there for longer than any time in a command, so nothing that
/// went out before belongs to it. Then the field stays, and what comes back is heard.
#[test]
fn a_command_begins_by_itself() {
    let mut room = Room::new();
    let gaps = [pair(240, 120), pair(400, 120)].concat();
    let said = gaps.clone();
    room.call(async move |hand| give(hand, FIELD, &said).await).expect("it is free");
    room.wait(6);
    assert_eq!(room.things.air.out(), []);
    room.wait(200);
    assert_eq!((room.things.air.does(), room.things.air.out()), (Does::Writes(Demodulation::Ask.field()), gaps));
    room.things.air.give(pair(200, 300).map(Some));
    room.wait(10);
    assert_eq!(room.pulses(), pair(200, 300).map(Some));
}
