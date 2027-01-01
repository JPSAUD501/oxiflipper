// SPDX-License-Identifier: GPL-3.0-only

//! What an app is at the cable: a device of its own, a keyboard, and serial ports, all behind the one [`Desk`].

#![allow(clippy::unwrap_used, reason = "a test that cannot go on has failed")]

use std::future::poll_fn;

use embassy_futures::{
    join::join,
    poll_once,
    select::{Either, select},
};
use embassy_time::{Duration, Instant, Timer};
use oxiflipper_hid::{Keyboard as Keys, Lamps, Name, Report, UsbIdentity};
use oxiflipper_kit::{Endpoint, EndpointKind, UsbClass, UsbInterface, Way};
use oxiflipper_usb::{
    Desk, Device, Heard, Keyboard, KeyboardState, Own, OwnState, PIECE, Role, Room, Serial, SerialState, Shape,
};

#[expect(dead_code, reason = "the other tests use the rest of it")]
mod computer;

use computer::{Cable, Refused, run};

const REPORT: [u8; 4] = [0x05, 0x01, 0x09, 0x05];
const IN: EndpointKind = EndpointKind::Interrupt { every: 4 };

/// A game controller, and beside it a port of two parts and a debugger for which Windows needs no driver.
const PARTS: [UsbInterface<'static>; 4] = [
    UsbInterface {
        report: &REPORT,
        ..UsbInterface::new(
            [3, 0, 0],
            &[],
            &[
                Endpoint { size: 8, ..Endpoint::new(1, Way::ToComputer, IN) },
                Endpoint { size: 8, ..Endpoint::new(1, Way::FromComputer, IN) },
            ],
        )
    },
    UsbInterface {
        parts_after: 1,
        ..UsbInterface::new([2, 2, 0], &[4, 0x24, 2, 0], &[Endpoint::new(2, Way::ToComputer, IN)])
    },
    UsbInterface::new([10, 0, 0], &[], &[Endpoint::new(3, Way::FromComputer, EndpointKind::Bulk)]),
    UsbInterface {
        is_for_winusb: true,
        ..UsbInterface::new(
            [0xFF, 0, 0],
            &[],
            &[Endpoint { extra: &[2, 0x25], ..Endpoint::new(4, Way::ToComputer, EndpointKind::Bulk) }],
        )
    },
];

fn all() -> Shape {
    let mut parts = PARTS;
    parts[3].name = Name::new("CMSIS-DAP v2");
    shape(&parts).unwrap()
}

fn class<'a>(interfaces: &'a [UsbInterface<'a>]) -> UsbClass<'a> {
    let (manufacturer, name) = (Name::new("Somebody"), Name::new("Many things"));
    let identity = UsbIdentity { vendor: 0x1209, product: 0x0001, manufacturer, name };
    UsbClass { version: 0x0114, serial: Name::new("7"), ..UsbClass::new(identity, interfaces) }
}

/// The app, which writes down all that it hears.
struct App<'d> {
    desk: &'d Desk,
    piece: [u8; PIECE],
}

impl App<'_> {
    async fn hears(&mut self) -> (Heard, &[u8]) {
        let heard = poll_fn(|cx| self.desk.poll_heard(cx, &mut self.piece)).await;
        let length = match heard {
            Heard::Bytes { length, .. } | Heard::Request { length, .. } => length,
            _ => 0,
        };
        (heard, &self.piece[..length])
    }

    async fn hears_bytes(&mut self, channel: u8, bytes: &[u8]) {
        assert_eq!(self.hears().await, (Heard::Bytes { channel, length: bytes.len() }, bytes));
    }

    fn hears_nothing(&mut self) {
        assert!(poll_once(self.hears()).is_pending());
    }
}

/// The device goes on for as long as the rest takes.
async fn with<R>(room: &Room<'_, dyn Role + '_>, role: impl Future<Output = !>, work: impl Future<Output = R>) -> R {
    match select(select(Device::new(room).run(), role), work).await {
        Either::First(Either::First(never) | Either::Second(never)) => never,
        Either::Second(result) => result,
    }
}

async fn own<R>(shape: &Shape, desk: &Desk, work: impl AsyncFnOnce(Cable, App<'_>) -> R) -> R {
    let cable = Cable::default();
    let room = Room::new(&cable, OwnState::new(shape, desk));
    with(&room, Own::new(&room).serve(), work(cable.clone(), App { desk, piece: [0; _] })).await
}

fn shape(interfaces: &[UsbInterface<'_>]) -> Option<Shape> {
    let mut shape = Shape::new();
    shape.take(&class(interfaces)).map(|()| shape)
}

#[test]
fn a_computer_reads_what_the_app_says_that_the_device_is() {
    run(own(&all(), &Desk::new(), async |cable, _| {
        cable.set_up().await;
        let device = cable.descriptor(1, 0, 0).await.unwrap();
        // Version 2.1, because of Windows, and in groups.
        assert_eq!(device, [18, 1, 0x10, 2, 0xEF, 2, 1, 8, 0x09, 0x12, 1, 0, 0x14, 1, 1, 2, 3, 1]);
        #[rustfmt::skip]
        let wanted = [
            &[9, 2, 119, 0, 4, 1, 0, 0xC0, 250][..],
            &[8, 11, 0, 1, 3, 0, 0, 0], &[9, 4, 0, 0, 2, 3, 0, 0, 0], &[9, 0x21, 0, 1, 0, 1, 0x22, 4, 0],
            &[7, 5, 0x81, 3, 8, 0, 4], &[7, 5, 1, 3, 8, 0, 4],
            &[8, 11, 1, 2, 2, 2, 0, 0], &[9, 4, 1, 0, 1, 2, 2, 0, 0], &[4, 0x24, 2, 0], &[7, 5, 0x82, 3, 64, 0, 4],
            &[9, 4, 2, 0, 1, 10, 0, 0, 0], &[7, 5, 3, 2, 64, 0, 0],
            &[8, 11, 3, 1, 0xFF, 0, 0, 0], &[9, 4, 3, 0, 1, 0xFF, 0, 0, 4], &[7, 5, 0x84, 2, 64, 0, 0], &[2, 0x25],
        ];
        assert_eq!(cable.descriptor(2, 0, 0).await.unwrap(), wanted.concat());
        let name: Vec<_> = "CMSIS-DAP v2".encode_utf16().flat_map(u16::to_le_bytes).collect();
        assert_eq!(cable.descriptor(3, 4, 0x0409).await.unwrap()[2..], name);
        assert_eq!(cable.descriptor(0x22, 0, 0).await.unwrap(), REPORT);
        assert_eq!(cable.descriptor(0x22, 0, 3).await, Err(Refused));
        let letters = |text: &str| text.encode_utf16().flat_map(u16::to_le_bytes).collect::<Vec<_>>();
        #[rustfmt::skip]
        let abilities = [
            &[5, 15, 40, 0, 2, 7, 16, 2, 0, 0, 0, 0][..], &[28, 16, 5, 0],
            &[0xDF, 0x60, 0xDD, 0xD8, 0x89, 0x45, 0xC7, 0x4C, 0x9C, 0xD2, 0x65, 0x9D, 0x9E, 0x64, 0x8A, 0x9F],
            &[0, 0, 3, 6, 178, 0, 0x20, 0],
        ];
        assert_eq!(cable.descriptor(15, 0, 0).await.unwrap(), abilities.concat());
        #[rustfmt::skip]
        let windows = [
            &[10, 0, 0, 0, 0, 0, 3, 6, 178, 0][..], &[8, 0, 1, 0, 0, 0, 168, 0], &[8, 0, 2, 0, 3, 0, 160, 0],
            &[20, 0, 3, 0], b"WINUSB\0\0\0\0\0\0\0\0\0\0",
            &[132, 0, 4, 0, 7, 0, 42, 0], &letters("DeviceInterfaceGUIDs\0"),
            &[80, 0], &letters("{CDB3B5AD-293B-4663-AA36-1AAE46463776}\0\0"),
        ];
        assert_eq!(cable.ask(0xC0, 0x20, 0, 7, 512).await.unwrap(), windows.concat());
        assert_eq!(cable.ask(0x80, 0, 0, 0, 2).await, Ok(vec![1, 0]));
        assert_eq!(cable.ask(0x81, 10, 0, 1, 1).await, Ok(vec![0]));
        assert_eq!(cable.ask(0x82, 0, 0, 0x81, 2).await, Ok(vec![0, 0]));
    }));
}

#[test]
fn what_cannot_be_is_refused_before_the_computer_sees_it() {
    let bulk = |number, way| Endpoint::new(number, way, EndpointKind::Bulk);
    let one = |endpoints: &[Endpoint<'_>]| shape(&[UsbInterface::new([0xFF, 0, 0], &[], endpoints)]).is_some();
    assert!(one(&[bulk(7, Way::ToComputer), bulk(7, Way::FromComputer)]));
    assert!(!one(&[bulk(0, Way::ToComputer)]));
    assert!(!one(&[bulk(8, Way::ToComputer)]));
    assert!(!one(&[bulk(1, Way::ToComputer), bulk(1, Way::ToComputer)]));
    assert!(!one(&[bulk(1, Way::ToComputer), Endpoint::new(1, Way::FromComputer, IN)]));
    assert!(!one(&[Endpoint { size: 63, ..bulk(1, Way::ToComputer) }]));
    assert!(!one(&[Endpoint { size: 1, ..Endpoint::new(1, Way::FromComputer, IN) }]));
    assert!(!one(&[Endpoint { extra: &[3, 0x25], ..bulk(1, Way::ToComputer) }]));
    let plain = UsbInterface::new([0xFF, 0, 0], &[], &[]);
    assert!(shape(&[]).is_none());
    assert!(shape(&[plain; 9]).is_none());
    assert!(shape(&[UsbInterface { parts_after: 1, ..plain }]).is_none());
    assert!(shape(&[UsbInterface { extra: &[2; 500], ..plain }, plain]).is_none());
}

#[test]
fn packets_keep_their_ends_and_a_slow_app_makes_the_computer_wait() {
    let desk = &Desk::new();
    run(own(&all(), desk, async |cable, mut app| {
        cable.set_up().await;
        assert_eq!(app.hears().await.0, Heard::IsThere(true));
        assert_eq!(desk.send(1, &[1; 10]), Some(10));
        assert_eq!(desk.send(1, &[2; 8]), Some(8));
        assert_eq!(desk.send(1, &[]), Some(0));
        assert_eq!(desk.send(3, &[1]), None);
        for wanted in [&[1; 8][..], &[1; 2], &[2; 8], &[]] {
            assert_eq!(cable.read(0x81).await, wanted);
        }

        // Only whole packets are taken, and there is news when more fit.
        let long = [7; 2048];
        let taken = desk.send(4, &long).unwrap();
        assert!(taken < long.len() && taken.is_multiple_of(64));
        app.hears_nothing();
        for _ in 0..taken / 64 {
            assert_eq!(cable.read(0x84).await, [7; 64]);
        }
        assert_eq!(app.hears().await.0, Heard::Room(4));

        // The app says nothing for a while, and the computer brings more than there is room for.
        let writing = async {
            for number in 0..40 {
                cable.write(3, &[number; 64]).await;
            }
        };
        let reading = async {
            Timer::after(Duration::from_millis(100)).await;
            for number in 0..40 {
                app.hears_bytes(3, &[number; 64]).await;
            }
        };
        join(writing, reading).await;
    }));
}

#[test]
fn the_app_answers_what_only_it_knows_and_nobody_waits_for_it_forever() {
    let desk = &Desk::new();
    run(own(&all(), desk, async |cable, mut app| {
        cable.set_up().await;
        assert_eq!(app.hears().await.0, Heard::IsThere(true));

        // It is asked something, and then told something.
        let ask = async |answer: Option<&[u8]>, app: &mut App<'_>| {
            let (heard, sent) = app.hears().await;
            assert_eq!((heard, sent), (Heard::Request { setup: [0xA1, 1, 5, 3, 0, 0, 20, 0], length: 0 }, &[][..]));
            Timer::after(Duration::from_millis(300)).await;
            assert!(desk.answer(answer));
            core::future::pending::<()>().await;
        };
        for (answer, wanted) in
            [(Some(&[9; 20][..]), Ok(vec![9; 20])), (Some(&[9; 30]), Ok(vec![9; 20])), (None, Err(Refused))]
        {
            let asking = cable.ask(0xA1, 1, 0x0305, 0, 20);
            let Either::First(heard) = select(asking, ask(answer, &mut app)).await else { unreachable!() };
            assert_eq!(heard, wanted);
        }
        let telling = async {
            let (heard, sent) = app.hears().await;
            assert_eq!(
                (heard, sent),
                (Heard::Request { setup: [0x21, 9, 0, 2, 0, 0, 3, 0], length: 3 }, &[1, 2, 3][..])
            );
            assert!(desk.answer(Some(&[])));
        };
        let (told, ()) = join(cable.tell(0x21, 9, 0x0200, 0, &[1, 2, 3]), telling).await;
        assert_eq!(told, Ok(()));
        assert_eq!(cable.tell(0x21, 9, 0x0200, 0, &[0; 513]).await, Err(Refused));

        // It never answers, and what it says too late is not the answer to the next one.
        let start = Instant::now();
        assert_eq!(cable.ask(0xC1, 1, 0, 0, 4).await, Err(Refused));
        assert_eq!(start.elapsed().as_secs(), 1);
        app.hears_nothing();
        let again = async {
            Timer::after(Duration::from_millis(10)).await;
            assert!(desk.answer(Some(&[1; 4])));
            assert!(matches!(app.hears().await.0, Heard::Request { .. }));
            assert!(desk.answer(Some(&[2; 4])));
        };
        let (asked, ()) = join(cable.ask(0xC1, 1, 0, 0, 4), again).await;
        assert_eq!(asked, Ok(vec![2; 4]));

        // The computer gives up first.
        select(cable.ask(0xC1, 1, 0, 0, 4), Timer::after(Duration::from_millis(10))).await;
        cable.set_up().await;
        assert_eq!(app.hears().await.0, Heard::IsThere(false));
        assert_eq!(app.hears().await.0, Heard::IsThere(true));
        app.hears_nothing();
    }));
}

#[test]
fn what_waits_for_one_computer_never_gets_to_the_next() {
    let desk = &Desk::new();
    run(own(&all(), desk, async |cable, mut app| {
        cable.set_up().await;
        assert_eq!(app.hears().await.0, Heard::IsThere(true));
        for _ in 0..4 {
            assert_eq!(desk.send(4, &[1; 64]), Some(64));
        }
        cable.sleep();
        assert_eq!(app.hears().await.0, Heard::IsAsleep(true));
        cable.wake();
        assert_eq!(app.hears().await.0, Heard::IsAsleep(false));
        // It is the same one, and gets the rest.
        assert_eq!(cable.read(0x84).await, [1; 64]);
        cable.write(3, &[5]).await;
        cable.set_up().await;
        assert_eq!(app.hears().await.0, Heard::IsThere(false));
        assert_eq!(app.hears().await.0, Heard::IsThere(true));
        assert_eq!(desk.send(4, &[2]), Some(1));
        assert_eq!(cable.read(0x84).await, [2]);
        app.hears_nothing();
    }));
}

#[test]
fn what_an_app_presses_gets_there_and_wakes_the_computer() {
    let (desk, cable) = (Desk::new(), Cable::default());
    let identity = UsbIdentity::default();
    let room = Room::new(&cable, KeyboardState::new(&identity));
    run(async {
        let mut app = App { desk: &desk, piece: [0; _] };
        let work = async {
            cable.set_up().await;
            assert_eq!(app.hears().await.0, Heard::IsThere(true));
            // That all of them are off is not the same as to say nothing.
            app.hears_nothing();
            cable.tell(0x21, 9, 0x0201, 0, &[1, 0]).await.unwrap();
            assert_eq!(app.hears().await.0, Heard::Lamps(Lamps::default()));
            cable.tell(0x21, 9, 0x0201, 0, &[1, 2]).await.unwrap();
            assert_eq!(app.hears().await.0, Heard::Lamps(Lamps::read(oxiflipper_hid::Link::Usb, &[1, 2]).unwrap()));
            cable.tell(0x00, 3, 1, 0, &[]).await.unwrap();
            cable.sleep();
            assert_eq!(app.hears().await.0, Heard::IsAsleep(true));
            desk.press(Report::Keyboard(Keys::default()));
            cable.asked_to_wake().await;
            assert_eq!(cable.read(0x81).await.len(), 9);
        };
        with(&room, desk.serve_keyboard(&mut Keyboard::new(&room)), work).await;
    });
}

#[test]
fn each_port_is_a_channel_of_its_own() {
    let (desk, cable) = (Desk::new(), Cable::default());
    let room = Room::new(&cable, SerialState::new(None, true));
    run(async {
        let mut app = App { desk: &desk, piece: [0; _] };
        let work = async {
            cable.set_up().await;
            assert_eq!(app.hears().await.0, Heard::IsThere(true));
            cable.tell(0x21, 0x22, 3, 2, &[]).await.unwrap();
            let Heard::Port(1, wanted) = app.hears().await.0 else { panic!("the second port was set") };
            assert!(wanted.is_ready && wanted.asks_to_send);
            assert_eq!(desk.send(1, b"hello"), Some(5));
            assert_eq!(cable.read(0x85).await, b"hello");
            cable.write(1, b"one").await;
            app.hears_bytes(0, b"one").await;
            cable.write(4, b"two").await;
            app.hears_bytes(1, b"two").await;
        };
        with(&room, desk.serve_ports(&mut Serial::both(&room)), work).await;
    });
    // The role is over, and the app hears of it.
    run(async {
        let mut app = App { desk: &desk, piece: [0; _] };
        assert_eq!(app.hears().await.0, Heard::IsThere(false));
    });
}
