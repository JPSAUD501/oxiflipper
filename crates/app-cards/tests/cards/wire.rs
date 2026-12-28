// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_app_cards::Hand;
use oxiflipper_calls::{Commands, ROW, Reader, RfidUse, WireUse, Writer};
use oxiflipper_edges::Key as _;
use oxiflipper_ibutton::{Command, Speed};
use oxiflipper_kit::{Ban, By, Leaves, Missing, Pin, Refusal, Which, WireTalk};
use oxiflipper_sandbox::Drivers as _;

use crate::room::{Room, Things, key, number, tag};

/// Reads the number of the only chip.
const TALK: WireUse<'static> =
    WireUse::Talk { how: WireTalk { speed: Speed::Regular, has_reset: true, pause: 0 }, write: &[0x33], read: 8 };

/// A thermometer that is none.
pub fn chip(pin: Pin) -> WireUse<'static> {
    const COMMANDS: &[Command<'static>] = &[
        Command { code: 0x44, takes: 0, says: &[], is_addressed: false },
        Command { code: 0xBE, takes: 0, says: &[0x50, 0x05], is_addressed: false },
    ];
    WireUse::Be {
        pin,
        number: number(5),
        knows_overdrive: false,
        commands: Commands::new(COMMANDS).expect("there are two"),
    }
}

/// The answer is as it crosses.
pub async fn does(hand: &mut Hand<'_, '_, Things>, ask: WireUse<'_>) -> Result<Vec<u8>, Refusal> {
    let mut room = [0; ROW];
    let mut to = Writer::new(&mut room);
    hand.one_wire(ask, &mut to).await?;
    let length = to.finish().expect("it fits");
    Ok(room[..length].to_vec())
}

fn asks(room: &mut Room, ask: WireUse<'static>) -> Result<Vec<u8>, Refusal> {
    room.call(async move |hand| does(hand, ask).await)
}

fn next(room: &mut Room, which: Which, after: Option<[u8; 8]>) -> Result<Option<[u8; 8]>, Refusal> {
    asks(room, WireUse::Next { which, after }).map(|answer| Reader::new(&answer).take().expect("it is a number"))
}

#[test]
fn a_chip_is_found_and_asked() {
    let mut room = Room::new();
    assert_eq!(asks(&mut room, TALK), Err(Refusal::NotAllowed(Ban::Key)));
    asks(&mut room, WireUse::Open(Pin::A4)).expect("it is free");
    let nobody = Refusal::Missing(Missing::Chip);
    assert_eq!((asks(&mut room, TALK), next(&mut room, Which::All, None)), (Err(nobody), Err(nobody)));

    room.things.wire.put(key(number(4), &[]));
    assert_eq!(asks(&mut room, TALK), Ok(number(4).to_vec()));
    assert_eq!(next(&mut room, Which::All, None), Ok(Some(number(4))));
    assert_eq!(next(&mut room, Which::All, Some(number(4))), Ok(None));
    assert_eq!(next(&mut room, Which::Family(0x28), None), Ok(None));

    room.things.wire.lose(By::Other);
    room.wait(0);
    assert_eq!(room.news(), [format!("Lost(OneWire, {:?})", Refusal::InUse(By::Other))]);
    assert_eq!(asks(&mut room, TALK), Err(Refusal::NotAllowed(Ban::Key)));
}

#[test]
fn a_master_tells_the_chip_that_the_device_is() {
    let mut room = Room::new();
    assert_eq!(asks(&mut room, chip(Pin::A6)), Err(Refusal::NotPossible));
    assert!(room.is_at_rest());
    asks(&mut room, chip(Pin::A4)).expect("it is free");

    // It skips the number, and asks for a measure.
    let tells = |room: &Room, times| {
        room.things.wire.with_chip(|chip| {
            for _ in 0..times {
                let presence = chip.rose(480).expect("it is there");
                chip.rose(presence.low);
                for byte in [0xCC_u8, 0x44] {
                    for bit in 0..8 {
                        chip.rose(if byte >> bit & 1 == 1 { 6 } else { 60 });
                    }
                }
            }
        });
    };
    tells(&room, 2);
    room.wait(0);
    assert_eq!(room.news(), ["Told(68, [])", "Told(68, [])"]);

    room.set_slow(true);
    tells(&room, 9);
    room.wait(100);
    room.set_slow(false);
    room.wait(100);
    let news = room.news();
    assert_eq!(news.last().map(String::as_str), Some("Broken(OneWire, 0)"), "{news:?}");

    // The person can look at other screens meanwhile.
    room.cards.leave(Leaves::Back);
    room.wait(0);
    assert!(room.things.wire.is_chip());
    room.cards.lock(true);
    room.wait(0);
    assert!(room.is_at_rest());
    assert_eq!(room.news(), ["Ended(OneWire, Stopped)"]);
}

/// The bench goes back from the antenna only when its job is over, and somebody else can ask for it in between.
#[test]
fn a_bench_that_somebody_else_takes_first_is_refused() {
    let mut room = Room::new();
    room.call(async |hand| hand.rfid(RfidUse::Be(tag(1))).await).expect("it is free");
    room.wait(0);
    let (cards, things) = (room.cards, room.things.clone());
    let answer = room.call(async move |hand| {
        cards.leave(Leaves::Back);
        things.want_bench(true);
        does(hand, chip(Pin::A4)).await
    });
    assert_eq!(answer, Err(Refusal::InUse(By::Other)));
    assert!(room.is_at_rest() && room.things.is_bench_free());
    room.things.want_bench(false);
    asks(&mut room, chip(Pin::A4)).expect("it is free again");
}
