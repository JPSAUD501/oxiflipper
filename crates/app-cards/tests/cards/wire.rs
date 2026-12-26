// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_calls::{Many, WireAnswer, WireUse};
use oxiflipper_edges::Key as _;
use oxiflipper_ibutton::{Command, Speed};
use oxiflipper_kit::{Ban, By, Leaves, Missing, Pin, Refusal, Which, WireTalk};
use oxiflipper_sandbox::Drivers as _;

use crate::room::{Room, key, number};

/// Reads the number of the only chip.
const TALK: WireUse<'static> =
    WireUse::Talk { how: WireTalk { speed: Speed::Regular, has_reset: true, pause: 0 }, write: &[0x33], read: 8 };

/// A thermometer that is none.
pub fn chip(pin: Pin) -> WireUse<'static> {
    const COMMANDS: &[Command<'static>] = &[
        Command { code: 0x44, takes: 0, says: &[], is_addressed: false },
        Command { code: 0xBE, takes: 0, says: &[0x50, 0x05], is_addressed: false },
    ];
    WireUse::Be { pin, number: number(5), knows_overdrive: false, commands: Many::new(COMMANDS) }
}

fn does(room: &mut Room, work: WireUse<'static>) -> (Result<WireAnswer, Refusal>, [u8; 8]) {
    room.call(async move |hand| {
        let mut read = [0; 8];
        let read_to = if let WireUse::Talk { read, .. } = work { read.into() } else { 0 };
        let answer = hand.one_wire(work, &mut read[..read_to]).await;
        (answer, read)
    })
}

#[test]
fn a_chip_is_found_and_asked() {
    let mut room = Room::new();
    assert_eq!(does(&mut room, TALK).0, Err(Refusal::NotAllowed(Ban::Key)));
    does(&mut room, WireUse::Open(Pin::A4)).0.expect("it is free");
    let next = |after| WireUse::Next { which: Which::All, after };
    let nobody = Err(Refusal::Missing(Missing::Chip));
    assert_eq!((does(&mut room, TALK).0, does(&mut room, next(None)).0), (nobody, nobody));

    room.things.wire.put(key(number(4), &[]));
    assert_eq!(does(&mut room, TALK), (Ok(WireAnswer::Done), number(4)));
    assert_eq!(does(&mut room, next(None)).0, Ok(WireAnswer::Chip(Some(number(4)))));
    assert_eq!(does(&mut room, next(Some(number(4)))).0, Ok(WireAnswer::Chip(None)));
    let other = WireUse::Next { which: Which::Family(0x28), after: None };
    assert_eq!(does(&mut room, other).0, Ok(WireAnswer::Chip(None)));

    room.things.wire.lose(By::Other);
    room.wait(0);
    assert_eq!(room.news(), [format!("Lost(OneWire, {:?})", Refusal::InUse(By::Other))]);
    assert_eq!(does(&mut room, TALK).0, Err(Refusal::NotAllowed(Ban::Key)));
}

#[test]
fn a_master_tells_the_chip_that_the_device_is() {
    let mut room = Room::new();
    assert_eq!(does(&mut room, chip(Pin::A6)).0, Err(Refusal::NotPossible));
    assert!(room.is_at_rest());
    does(&mut room, chip(Pin::A4)).0.expect("it is free");

    // It skips the number, and asks for a measure.
    let asks = |room: &Room, times| {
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
    asks(&room, 2);
    room.wait(0);
    assert_eq!(room.news(), ["Told(68, [])", "Told(68, [])"]);

    room.set_slow(true);
    asks(&room, 9);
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
