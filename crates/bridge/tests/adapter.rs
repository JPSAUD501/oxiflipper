// SPDX-License-Identifier: GPL-3.0-only

#![allow(clippy::unwrap_used, reason = "a test that cannot go on has failed")]

use std::{
    cell::{Cell, RefCell},
    collections::VecDeque,
    future::{pending, poll_fn},
    pin::pin,
    task::{Context, Poll, Waker},
};

use embassy_futures::{
    poll_once,
    select::{Either3, select3},
};
use embassy_time::{Duration, Timer};
use oxiflipper_bridge::{Came, Hears, Lost, Own, START, Speaks, Tally, Wire};
use oxiflipper_header::Line;
use oxiflipper_ports::{Bridge, Computer, Uart};
use oxiflipper_usb::{LineCoding, ParityType, Raised, Room, Serial, StopBits};

#[path = "../../usb/tests/computer/mod.rs"]
#[expect(dead_code, reason = "the tests of the roles use the rest")]
mod computer;

use computer::{Cable, Driver, run};

const HOW: Bridge = Bridge {
    uart: Uart::First,
    speed: None,
    format: None,
    lines: None,
    inverts: false,
    sends_high: None,
    is_second: false,
};

/// What is plugged into the pins: it writes down each message and its speed, and has some to say.
struct Pins {
    says: RefCell<VecDeque<u8>>,
    heard: RefCell<Vec<(u32, Vec<u8>)>>,
    speed: Cell<u32>,
}

struct Side<'p>(&'p Pins);

struct Port<'p>(Side<'p>, Side<'p>);

impl<'p> Wire for Port<'p> {
    type Hears = Side<'p>;
    type Speaks = Side<'p>;

    fn halves(&mut self) -> (&mut Side<'p>, &mut Side<'p>) {
        (&mut self.0, &mut self.1)
    }

    fn change(&mut self, line: Line) {
        self.0.0.speed.set(line.speed);
    }
}

impl Hears for Side<'_> {
    async fn hear(&mut self, room: &mut [u8]) -> Came {
        let said: Vec<u8> = {
            let mut says = self.0.says.borrow_mut();
            let count = room.len().min(says.len());
            says.drain(..count).collect()
        };
        if said.is_empty() {
            return pending().await;
        }
        room[..said.len()].copy_from_slice(&said);
        Came::Bytes(said.len())
    }
}

impl Speaks for Side<'_> {
    async fn say(&mut self, bytes: &[u8]) {
        let speed = self.0.speed.get();
        Timer::after(Duration::from_millis(bytes.len() as u64 * 10_000 / u64::from(speed) + 1)).await;
        assert_eq!(speed, self.0.speed.get(), "the speed changed in the middle of a message");
        self.0.heard.borrow_mut().push((speed, bytes.to_vec()));
    }
}

/// The adapter works for as long as the computer does.
fn with(pins: &Pins, tally: &Tally, raise: impl FnMut(Raised), work: impl AsyncFnOnce(&Cable)) {
    with_own(pins, tally, &Own::new(), raise, work);
}

fn with_own(pins: &Pins, tally: &Tally, own: &Own, raise: impl FnMut(Raised), work: impl AsyncFnOnce(&Cable)) {
    run(async {
        let cable = Cable::default();
        let mut room = Room::default();
        let (mut device, [mut port]) = Serial::start(Driver(cable.clone()), &mut room, None);
        let mut wire = Port(Side(pins), Side(pins));
        let adapter = oxiflipper_bridge::run(&mut port, &mut wire, raise, &HOW, tally, own);
        let computer = async {
            cable.set_up().await;
            work(&cable).await;
        };
        match select3(device.run(), adapter, computer).await {
            Either3::First(never) | Either3::Second(never) => never,
            Either3::Third(()) => {}
        }
    });
}

fn pins() -> Pins {
    Pins { says: RefCell::default(), heard: RefCell::default(), speed: Cell::new(START.speed) }
}

async fn ask_for(cable: &Cable, speed: u32) {
    let coding = LineCoding::new(speed, StopBits::One, ParityType::None, 8);
    cable.tell(0x21, 0x20, 0, 0, &coding.to_bytes()).await.unwrap();
}

async fn raise(cable: &Cable, bits: u16) {
    cable.tell(0x21, 0x22, bits, 0, &[]).await.unwrap();
}

/// esptool does it in this order to start the loader of a board, with a pause between them that the computer keeps.
#[test]
fn a_board_sees_each_change_of_rts_and_dtr_in_its_order() {
    let seen = RefCell::new(Vec::new());
    with(
        &pins(),
        &Tally::default(),
        |raised| seen.borrow_mut().push(raised),
        async |cable| {
            // Nobody else gets to look between them.
            for bits in [0b00, 0b10, 0b11, 0b01, 0b00] {
                raise(cable, bits).await;
            }
            Timer::after_millis(1).await;
        },
    );
    let bits = |raised: &Raised| (u8::from(raised.asks_to_send), u8::from(raised.is_ready));
    let seen: Vec<_> = seen.borrow().iter().map(bits).collect();
    assert!(seen.ends_with(&[(0, 0), (1, 0), (1, 1), (0, 1), (0, 0)]), "{seen:?}");
}

#[test]
fn what_was_said_before_a_new_speed_goes_out_at_the_old_one() {
    let pins = pins();
    with(
        &pins,
        &Tally::default(),
        |_| {},
        async |cable| {
            ask_for(cable, 9_600).await;
            for _ in 0..8 {
                cable.write(1, &[1; 64]).await;
            }
            ask_for(cable, 57_600).await;
            cable.write(1, &[2; 10]).await;
            Timer::after_secs(2).await;
        },
    );
    let at =
        |speed| pins.heard.borrow().iter().filter(|(at, _)| *at == speed).flat_map(|(_, said)| said.clone()).collect();
    let (before, after): (Vec<u8>, Vec<u8>) = (at(9_600), at(57_600));
    assert_eq!((before, after), (vec![1; 512], vec![2; 10]));
}

/// The end of one is a pause, for what listens to Modbus.
#[test]
fn a_message_leaves_in_one_piece() {
    let pins = pins();
    let messages: [Vec<u8>; 3] = [vec![1; 5], vec![2; 200], vec![3; 256]];
    with(
        &pins,
        &Tally::default(),
        |_| {},
        async |cable| {
            for message in &messages {
                for packet in message.chunks(64) {
                    cable.write(1, packet).await;
                }
                Timer::after_millis(200).await;
            }
        },
    );
    let heard: Vec<_> = pins.heard.borrow().iter().map(|(_, said)| said.clone()).collect();
    assert_eq!(heard, messages);
}

#[test]
fn what_the_device_sends_goes_between_the_messages_of_the_computer() {
    let (pins, tally, own) = (pins(), Tally::default(), Own::new());
    let mut nobody = Context::from_waker(Waker::noop());
    assert!(own.poll_put(&mut nobody, b"early").is_pending(), "no adapter would send it");
    with_own(
        &pins,
        &tally,
        &own,
        |_| {},
        async |cable| {
            cable.write(1, &[1; 64]).await;
            cable.write(1, &[1; 36]).await;
            let sent = [2; 80];
            let mut left = &sent[..];
            while !left.is_empty() {
                left = &left[poll_fn(|cx| own.poll_put(cx, left)).await..];
            }
            Timer::after_millis(200).await;
            cable.write(1, &[3; 10]).await;
            Timer::after_millis(200).await;
        },
    );
    let heard: Vec<_> = pins.heard.borrow().iter().map(|(_, said)| (said[0], said.len())).collect();
    assert_eq!(heard, [(1, 100), (2, 64), (2, 16), (3, 10)]);
    assert_eq!(tally.passed(Waker::noop()).map(|passed| (passed.to_pin, passed.lost)), Some((190, 0)));
    assert!(own.poll_put(&mut nobody, b"late").is_pending());
}

#[test]
fn what_the_computer_does_not_take_is_counted_until_it_takes_it_again() {
    let (pins, tally) = (pins(), Tally::default());
    let waker = Waker::noop();
    let sent: Vec<u8> = (0..=255).cycle().take(1000).collect();
    pins.says.borrow_mut().extend(&sent);
    let mut taken = Vec::new();
    with(
        &pins,
        &tally,
        |_| {},
        async |cable| {
            // Two seconds are enough for it to see that nobody listens.
            Timer::after_secs(2).await;
            assert_eq!(tally.computer(), Computer::Closed);
            while let Poll::Ready(packet) = {
                let read = pin!(cable.read(0x82));
                poll_once(read)
            } {
                taken.extend(packet);
                embassy_futures::yield_now().await;
            }
        },
    );
    let passed = tally.passed(waker).unwrap();
    assert_eq!(passed.from_pin as usize, taken.len());
    assert_eq!(passed.from_pin + passed.lost, 1000);
    assert_eq!(tally.lost(), Lost { to_pin: 0, from_pin: passed.lost });
    assert!(passed.lost > 0 && sent.starts_with(&taken));
    let mut news = pin!(poll_fn(|cx| tally.passed(cx.waker()).map_or(Poll::Pending, Poll::Ready)));
    assert!(poll_once(news.as_mut()).is_pending());
}
