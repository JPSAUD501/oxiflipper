// SPDX-License-Identifier: GPL-3.0-only

#![allow(clippy::unwrap_used, reason = "a test that cannot go on has failed")]

use std::{
    cell::{Cell, RefCell},
    collections::VecDeque,
    future::{Future, poll_fn},
    pin::pin,
    task::{Context, Poll, Waker},
};

use embassy_futures::{
    poll_once,
    select::{Either3, select3},
};
use embassy_time::{Duration, Instant, Timer};
use oxiflipper_bridge::{Came, Lost, Own, START, Tally, Wire};
use oxiflipper_header::Line;
use oxiflipper_ports::{Bridge, Computer, Uart};
use oxiflipper_usb::{Device, LineCoding, Raised, Room, Serial, SerialState};

#[path = "../../usb/tests/computer/mod.rs"]
#[expect(dead_code, reason = "the tests of the roles use the rest")]
mod computer;

use computer::{Cable, run};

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

struct Port<'p, R> {
    pins: &'p Pins,
    raise: R,
    /// A message on its way, and when its last bit is on the wire.
    going: Option<(Vec<u8>, Instant)>,
}

impl<R: FnMut(Raised)> Wire for Port<'_, R> {
    fn poll_hear(&mut self, _: &mut Context<'_>, room: &mut [u8]) -> Poll<Came> {
        let mut says = self.pins.says.borrow_mut();
        let count = room.len().min(says.len());
        room.iter_mut().zip(says.drain(..count)).for_each(|(to, from)| *to = from);
        if count == 0 { Poll::Pending } else { Poll::Ready(Came::Bytes(count)) }
    }

    fn say(&mut self, bytes: &[u8]) -> usize {
        let takes = Duration::from_millis(bytes.len() as u64 * 10_000 / u64::from(self.pins.speed.get()) + 1);
        assert!(self.going.replace((bytes.to_vec(), Instant::now() + takes)).is_none(), "one message at a time");
        bytes.len()
    }

    fn poll_said(&mut self, cx: &mut Context<'_>) -> Poll<()> {
        let Some((message, until)) = self.going.take() else { return Poll::Pending };
        if Instant::now() < until && pin!(Timer::at(until)).poll(cx).is_pending() {
            self.going = Some((message, until));
            return Poll::Pending;
        }
        self.pins.heard.borrow_mut().push((self.pins.speed.get(), message));
        Poll::Ready(())
    }

    fn change(&mut self, line: Line) {
        assert!(self.going.is_none(), "the speed changes in the middle of a message");
        self.pins.speed.set(line.speed);
    }

    fn raise(&mut self, raised: Raised) {
        (self.raise)(raised);
    }
}

/// The adapter works for as long as the computer does.
fn with(pins: &Pins, tally: &Tally, raise: impl FnMut(Raised), work: impl AsyncFnOnce(&Cable)) {
    with_own(pins, tally, &Own::new(), raise, work);
}

fn with_own(pins: &Pins, tally: &Tally, own: &Own, raise: impl FnMut(Raised), work: impl AsyncFnOnce(&Cable)) {
    run(async {
        let cable = Cable::default();
        let room = Room::new(&cable, SerialState::new(None, false));
        let (mut device, mut port) = (Device::new(&room), Serial::first(&room));
        let mut wire = Port { pins, raise, going: None };
        let adapter = oxiflipper_bridge::run(&mut port, &mut wire, &HOW, tally, own);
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
    let coding = LineCoding { speed, ..LineCoding::default() };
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

/// It begins while a message of the computer is on its way, and another one of the computer waits behind it.
#[test]
fn what_the_device_says_goes_out_between_two_messages() {
    let (pins, tally, own) = (pins(), Tally::default(), Own::new());
    let say = async |bytes: &[u8]| poll_fn(|cx| own.poll_say(cx, bytes)).await;
    assert!(poll_once(say(&[9])).is_pending(), "nobody would send it");
    with_own(
        &pins,
        &tally,
        &own,
        |_| {},
        async |cable| {
            ask_for(cable, 9_600).await;
            cable.write(1, &[1; 20]).await;
            Timer::after_millis(5).await;
            assert_eq!(say(&[2; 30]).await, 30);
            Timer::after_millis(1).await;
            cable.write(1, &[3; 10]).await;
            Timer::after_secs(1).await;
        },
    );
    let heard: Vec<_> = pins.heard.borrow().iter().map(|(_, said)| said.clone()).collect();
    assert_eq!(heard, [vec![1; 20], vec![2; 30], vec![3; 10]]);
    assert_eq!(tally.passed(Waker::noop()).unwrap().to_pin, 60);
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
