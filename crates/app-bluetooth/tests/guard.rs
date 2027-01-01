// SPDX-License-Identifier: GPL-3.0-only

//! What an app gets by Bluetooth when it asks for more than it may, and when others come and go around it.

use std::{
    cell::RefCell,
    collections::VecDeque,
    rc::Rc,
    task::{Context, Poll, Waker},
};

use oxiflipper_app_bluetooth::{AppBluetooth, Link, PIECE, Radio, Who};
use oxiflipper_hid::{Key, Keyboard, Lamps, Mouse, Report};
use oxiflipper_kit::{
    AppIdentity, Ban, Bluetooth, BluetoothProfile, BluetoothRole, BluetoothService, By, Ending, Leaves, Missing, News,
    Part, Refusal, Right, Rights,
    bluetooth::{
        Address, AddressKind, Beacon, Characteristic, Name, Pace, Pairing, Power, Properties, Security, Size, Uuid,
    },
};
use oxiflipper_ports::Silent;
use oxiflipper_second_core::{AppFolder, AppRole, AppUse, Head, Layout, Me};

/// The radio as the test has it, and what the app got from it.
struct State {
    link: Link,
    is: Option<AppUse>,
    layout: Layout,
    beacon: Option<Beacon>,
    silent: Option<Silent>,
    forgot: Vec<AppFolder>,
    has_room: bool,
    reports: Vec<Report>,
    values: Vec<(u8, Vec<u8>)>,
    written: VecDeque<(Head, Vec<u8>)>,
    lost: u16,
}

#[derive(Clone)]
struct Pretend(Rc<RefCell<State>>);

impl Pretend {
    fn new() -> Self {
        Self(Rc::new(RefCell::new(State {
            link: Link::Nobody,
            is: None,
            layout: Layout::EMPTY,
            beacon: None,
            silent: None,
            forgot: Vec::new(),
            has_room: true,
            reports: Vec::new(),
            values: Vec::new(),
            written: VecDeque::new(),
            lost: 0,
        })))
    }

    fn with<T>(&self, change: impl FnOnce(&mut State) -> T) -> T {
        change(&mut self.0.borrow_mut())
    }

    fn write(&self, channel: u8, bytes: &[u8]) {
        let head = Head { channel, length: bytes.len() as u16, starts: true, goes_on: false };
        self.with(|state| state.written.push_back((head, bytes.to_vec())));
    }
}

fn ready_when<T>(is_new: bool, now: T) -> Poll<T> {
    if is_new { Poll::Ready(now) } else { Poll::Pending }
}

impl Radio for Pretend {
    fn begin(&mut self, app: AppUse, layout: &Layout) -> Result<(), Refusal> {
        self.with(|state| (state.is, state.layout) = (Some(app), *layout));
        Ok(())
    }

    fn end(&mut self) {
        self.with(|state| state.is = None);
    }

    fn link(&self) -> Link {
        self.0.borrow().link
    }

    fn poll_link(&mut self, _: &mut Context<'_>, known: Link) -> Poll<Link> {
        ready_when(self.link() != known, self.link())
    }

    fn forget(&mut self, folder: AppFolder) -> bool {
        self.with(|state| state.forgot.push(folder));
        true
    }

    fn set_beacon(&mut self, beacon: Option<Beacon>) {
        self.with(|state| state.beacon = beacon);
    }

    fn silent(&self) -> Option<Silent> {
        self.0.borrow().silent
    }

    fn poll_silent(&mut self, _: &mut Context<'_>, known: Option<Silent>) -> Poll<Option<Silent>> {
        ready_when(self.silent() != known, self.silent())
    }

    fn report(&mut self, report: Report) -> bool {
        self.with(|state| state.reports.push(report));
        true
    }

    fn poll_reported(&mut self, _: &mut Context<'_>) -> Poll<bool> {
        ready_when(self.0.borrow().has_room, true)
    }

    fn write(&mut self, bytes: &[u8]) -> usize {
        self.with(|state| state.values.push((0, bytes.to_vec())));
        bytes.len()
    }

    fn part(&self, channel: u8) -> Option<Characteristic> {
        self.0.borrow().layout.part(channel).copied()
    }

    fn set(&mut self, channel: u8, value: &[u8]) -> bool {
        self.with(|state| {
            if state.has_room {
                state.values.push((channel, value.to_vec()));
            }
            state.has_room
        })
    }

    fn poll_room(&mut self, _: &mut Context<'_>) -> Poll<()> {
        ready_when(self.0.borrow().has_room, ())
    }

    fn poll_written(&mut self, _: &mut Context<'_>, piece: &mut [u8; PIECE]) -> Poll<Head> {
        let Some((head, bytes)) = self.with(|state| state.written.pop_front()) else { return Poll::Pending };
        piece[..bytes.len()].copy_from_slice(&bytes);
        Poll::Ready(head)
    }

    fn poll_lost(&mut self, _: &mut Context<'_>) -> Poll<u16> {
        let lost = self.with(|state| std::mem::take(&mut state.lost));
        ready_when(lost != 0, lost)
    }

    fn poll_lamps(&mut self, _: &mut Context<'_>) -> Poll<Lamps> {
        Poll::Pending
    }
}

const TYPES: Rights = Rights::NONE.with(Right::Keyboard);
const SERVES: Rights = Rights::NONE.with(Right::Accessory);
const FLIPPER: Address = Address([0x80, 0xE1, 0x26, 1, 2, 3]);

fn app(named: Rights, given: Rights) -> (AppBluetooth<'static, Pretend>, Pretend) {
    let radio = Pretend::new();
    let device = Me { address: FLIPPER, name: Name::new("Oxi"), case: None };
    let who = Who { device, folder: AppFolder::new("sensor"), name: "Sensor", named, given };
    (AppBluetooth::new(radio.clone(), who), radio)
}

/// All that the app hears now, in words.
fn news(app: &mut AppBluetooth<'_, Pretend>) -> Vec<String> {
    let mut all = Vec::new();
    while let Poll::Ready(news) = app.poll_news(&mut Context::from_waker(Waker::noop())) {
        all.push(match news {
            News::Bytes(Part::Bluetooth, channel, bytes) => format!("{} on {channel}", bytes.escape_ascii()),
            News::Connected(Part::Bluetooth, is_there) => format!("somebody is there: {is_there}"),
            other => format!("{other:?}"),
        });
    }
    all
}

fn part(size: Size) -> Characteristic {
    let (uuid, properties) = (Uuid::Short(0xAA01), Properties::READ.and(Properties::NOTIFY));
    Characteristic { uuid, properties, security: Security::Encrypted, size, report: None }
}

fn beacon(last: u8, pace: Pace, byte: u8) -> Beacon {
    let address = Address([0xC0, 1, 2, 3, 4, last]);
    Beacon::new(address, AddressKind::RandomStatic, pace, Power::up_to_dbm(0), &[2, 0xFF, byte]).expect("it fits")
}

const CONTROLS: BluetoothRole<'static> = BluetoothRole::Controls(AppIdentity {
    name: Name::EMPTY,
    address: oxiflipper_hid::AppAddress::Own,
    pairing: Pairing::Open,
    remembers: true,
});
const NOT_WITHOUT_A_KEY: Result<(), Refusal> = Err(Refusal::NotAllowed(Ban::Key));

fn letter(key: Key) -> Report {
    let mut keyboard = Keyboard::default();
    keyboard.keys.press(key);
    Report::Keyboard(keyboard)
}

#[test]
fn nothing_begins_without_the_right_a_key_and_an_open_lock() {
    let (mut typist, radio) = app(TYPES, Rights::NONE);
    typist.set_key(true);
    assert_eq!(typist.be(CONTROLS), Err(Refusal::NotAllowed(Ban::Right(Right::Keyboard))));

    let (mut sensor, radio_of_it) = app(SERVES, SERVES);
    let serial = BluetoothRole::Serial(AppIdentity::default());
    assert_eq!(sensor.be(serial), NOT_WITHOUT_A_KEY);
    sensor.set_key(true);
    assert_eq!(sensor.be(CONTROLS), Err(Refusal::NotAllowed(Ban::Right(Right::Keyboard))));
    // It says that it is something else, and it could type all the same.
    for uuid in [Uuid::Short(0x1812), Uuid::Long(0x0000_1812_0000_1000_8000_0080_5F9B_34FB)] {
        let services = [BluetoothService { uuid, parts: &[part(Size::UpTo(8))] }];
        let profile = BluetoothProfile {
            who: AppIdentity::default(),
            service: Uuid::Short(0x180F),
            appearance: 0,
            services: &services,
        };
        assert_eq!(sensor.be(BluetoothRole::Profile(&profile)), Err(Refusal::NotAllowed(Ban::Right(Right::Keyboard))));
    }
    sensor.set_locked(true);
    assert_eq!(sensor.be(serial), Err(Refusal::NotAllowed(Ban::Locked)));
    assert_eq!(sensor.forget(), Err(Refusal::NotAllowed(Ban::Locked)));
    assert!(radio.with(|state| state.is.is_none()) && radio_of_it.with(|state| state.is.is_none()));
}

#[test]
fn who_pairs_with_an_app_always_proves_it() {
    let (mut typist, radio) = app(TYPES, TYPES);
    typist.set_key(true);
    assert_eq!(typist.be(CONTROLS), Ok(()));
    let is = radio.with(|state| state.is).expect("it is something");
    assert_eq!((is.what, is.folder.as_str()), (AppRole::Controls, "sensor"));
    assert_eq!((is.profile.pairing, is.profile.keeps_devices), (Pairing::CompareCodes, true));
    assert!(is.profile.address != FLIPPER && is.profile.name.as_str() == "Sensor Oxi");
}

#[test]
fn back_ends_what_types_and_leaves_what_serves() {
    let (mut both, radio) = app(TYPES.with(Right::Accessory), TYPES.with(Right::Accessory));
    both.set_key(true);
    assert_eq!(both.be(CONTROLS), Ok(()));
    assert!(both.is_sending());
    both.leave(Leaves::Back);
    assert!(radio.with(|state| state.is.is_none()));
    assert_eq!(news(&mut both), ["Ended(Bluetooth, Stopped)"]);

    assert_eq!(both.be(BluetoothRole::Serial(AppIdentity::default())), Ok(()));
    both.leave(Leaves::Panel);
    assert!(radio.with(|state| state.is.is_some()) && news(&mut both).is_empty());
    both.set_locked(true);
    assert!(radio.with(|state| state.is.is_none()));
    assert_eq!(news(&mut both), ["Ended(Bluetooth, Stopped)"]);
    // What it stopped itself is no news.
    both.set_locked(false);
    assert_eq!(both.be(CONTROLS), Ok(()));
    both.leave(Leaves::Back);
    both.stop(Part::Bluetooth);
    assert!(news(&mut both).is_empty());
}

#[test]
fn what_is_pressed_gets_there_in_order_and_the_last_always() {
    let (mut typist, radio) = app(TYPES, TYPES);
    typist.set_key(true);
    assert_eq!(typist.press(letter(Key::A)), NOT_WITHOUT_A_KEY);
    assert_eq!(typist.be(CONTROLS), Ok(()));
    assert_eq!(typist.press(letter(Key::A)), Err(Refusal::Missing(Missing::Computer)));
    radio.with(|state| (state.link, state.has_room) = (Link::There(1), false));
    assert_eq!(news(&mut typist), ["somebody is there: true"]);
    for _ in 0..40 {
        assert_eq!(typist.press(letter(Key::A)), Ok(()));
    }
    let up = Report::Keyboard(Keyboard::default());
    let moved = Report::Mouse(Mouse::default());
    assert_eq!((typist.press(moved), typist.press(up)), (Ok(()), Ok(())));
    // One is on its way, and the others wait for it.
    assert!(news(&mut typist).is_empty());
    assert_eq!(radio.with(|state| state.reports.len()), 1);
    radio.with(|state| state.has_room = true);
    assert!(news(&mut typist).is_empty());
    let got = radio.with(|state| state.reports.clone());
    assert!(got.contains(&moved) && got.contains(&up) && got.len() < 20);
    assert_eq!(got.iter().rfind(|report| matches!(report, Report::Keyboard(_))), Some(&up));
}

fn with_profile() -> (AppBluetooth<'static, Pretend>, Pretend) {
    let (mut sensor, radio) = app(SERVES, SERVES);
    let first = [part(Size::Always(2)), part(Size::UpTo(512))];
    let services = [BluetoothService { uuid: Uuid::Short(0xAA00), parts: &first }];
    let who = AppIdentity::default();
    let profile = BluetoothProfile { who, service: Uuid::Short(0xAA00), appearance: 0, services: &services };
    sensor.set_key(true);
    radio.with(|state| state.link = Link::Waits);
    assert_eq!(sensor.be(BluetoothRole::Profile(&profile)), Ok(()));
    sensor.set_key(false);
    (sensor, radio)
}

/// The radio still has the phone of the person when the app gives its first value.
#[test]
fn a_value_waits_until_the_radio_is_the_apps() {
    let (mut sensor, radio) = with_profile();
    assert_eq!(sensor.send(0, &[1]), Err(Refusal::NotPossible));
    assert_eq!(sensor.send(2, &[1]), Err(Refusal::NotPossible));
    assert_eq!((sensor.send(0, &[1, 2]), sensor.send(1, &[7; 512])), (Ok(2), Ok(512)));
    assert_eq!(sensor.send(1, &[8; 512]), Ok(0), "there is no room");
    assert!(news(&mut sensor).is_empty() && radio.with(|state| state.values.is_empty()));
    radio.with(|state| state.link = Link::Nobody);
    assert!(news(&mut sensor).is_empty());
    assert_eq!(radio.with(|state| std::mem::take(&mut state.values)), [(0, vec![1, 2]), (1, vec![7; 512])]);
    assert_eq!(sensor.send(1, &[8; 512]), Ok(512));
}

#[test]
fn what_came_before_somebody_left_is_heard_before_that() {
    let (mut sensor, radio) = with_profile();
    radio.with(|state| state.link = Link::There(1));
    radio.write(1, b"first");
    radio.write(1, b"second");
    assert_eq!(news(&mut sensor), ["somebody is there: true", "first on 1", "second on 1"]);
    radio.write(1, b"last");
    radio.with(|state| (state.link, state.lost) = (Link::Nobody, 0b10));
    assert_eq!(news(&mut sensor), ["last on 1", "Broken(Bluetooth, 1)", "somebody is there: false"]);
    // Another came so soon that the app never saw that nobody was there.
    radio.with(|state| state.link = Link::There(2));
    assert_eq!(news(&mut sensor), ["somebody is there: true"]);
    radio.with(|state| state.link = Link::There(3));
    assert_eq!(news(&mut sensor), ["somebody is there: false", "somebody is there: true"]);
}

#[test]
fn an_app_hears_once_why_it_is_nothing_any_more() {
    for (link, why) in [(Link::Taken, Refusal::InUse(By::Other)), (Link::Impossible, Refusal::NotPossible)] {
        let (mut sensor, radio) = with_profile();
        radio.with(|state| state.link = link);
        // These bytes are of whoever has the radio now.
        radio.write(1, b"of another");
        assert_eq!(news(&mut sensor), [format!("{:?}", News::Ended(Part::Bluetooth, Ending::Refused(why)))]);
        assert!(radio.with(|state| state.is.is_none() && state.written.len() == 1));
        assert_eq!(sensor.send(1, b"more"), Err(Refusal::NotAllowed(Ban::Key)));
    }
}

#[test]
fn a_beacon_says_something_new_without_a_key_and_is_another_device_with_one() {
    let (mut sensor, radio) = app(SERVES, Rights::NONE);
    let pace = Pace::between(100, 150);
    assert_eq!(sensor.beacon(&beacon(1, pace, 1)), NOT_WITHOUT_A_KEY);
    sensor.set_key(true);
    assert_eq!(sensor.beacon(&beacon(1, Pace { least: 1, most: 1 }, 1)), Err(Refusal::NotPossible));
    assert_eq!(sensor.beacon(&beacon(1, pace, 1)), Ok(()));
    sensor.set_key(false);
    assert_eq!(sensor.beacon(&beacon(1, pace, 2)), Ok(()));
    assert_eq!(sensor.beacon(&beacon(2, pace, 2)), NOT_WITHOUT_A_KEY);
    assert_eq!(radio.with(|state| state.beacon), Some(beacon(1, pace, 2)));

    // The device does something that nothing may disturb.
    radio.with(|state| state.silent = Some(Silent::InUse));
    assert_eq!(news(&mut sensor), ["Ended(Beacon, Refused(InUse(Other)))"]);
    assert_eq!(radio.with(|state| state.beacon), None);
    radio.with(|state| state.silent = None);
    assert_eq!(sensor.beacon(&beacon(1, pace, 3)), NOT_WITHOUT_A_KEY, "that is over");
}

#[test]
fn nothing_is_left_of_an_app_that_is_gone() {
    let (mut sensor, radio) = with_profile();
    sensor.set_key(true);
    assert_eq!(sensor.beacon(&beacon(1, Pace::between(100, 150), 1)), Ok(()));
    drop(sensor);
    assert!(radio.with(|state| state.is.is_none() && state.beacon.is_none()));
}

#[test]
fn an_app_forgets_only_after_it_ended() {
    let (mut sensor, radio) = with_profile();
    assert_eq!(sensor.forget(), Ok(()));
    assert!(radio.with(|state| state.is.is_none()));
    assert_eq!(radio.with(|state| state.forgot.clone()), [AppFolder::new("sensor")]);
    assert!(news(&mut sensor).is_empty());
}
