// SPDX-License-Identifier: GPL-3.0-only

//! The beacon of an app, and who paired with it.

mod common;
#[path = "common/plain.rs"]
mod plain;

use oxiflipper_design::Key;
use oxiflipper_kit::{
    AppIdentity, Ban, BluetoothRole, Ending, News, Part, Refusal, Right, Rights, With,
    bluetooth::{Address, AddressKind, Beacon, Pace, Pairing, Power},
    hid::Lamps,
};
use oxiflipper_stage::Act;
use plain::{Does, stage};

fn beacon(address: u8, says: u8) -> Beacon {
    let (kind, pace) = (AddressKind::RandomStatic, Pace::between(1000, 1100));
    Beacon::new(Address([0xC0, 0, 0, 0, 0, address]), kind, pace, Power::up_to_dbm(0), &[2, 0xFF, says])
        .expect("it fits")
}

/// OK sends a beacon that says something else each second, Left becomes a keyboard, Right a serial port that nobody could
/// get to, Up forgets who paired, and Down sends for another address.
struct Weather {
    said: Vec<Result<(), Refusal>>,
    ended: Vec<(Part, Ending)>,
    wakes: Option<u32>,
}

impl Does for Weather {
    const RIGHTS: Rights = Rights::NONE.with(Right::Keyboard).with(Right::Accessory);

    fn open(with: &mut With<'_>) -> Self {
        let at_once = with.hardware.bluetooth().beacon(&beacon(1, 0));
        Self { said: vec![at_once], ended: Vec::new(), wakes: None }
    }

    fn key(&mut self, key: Key, with: &mut With<'_>) {
        let bluetooth = with.hardware.bluetooth();
        self.said.push(match key {
            Key::Ok => {
                self.wakes = Some(with.now.wrapping_add(1000));
                bluetooth.beacon(&beacon(1, 0))
            }
            Key::Left => bluetooth.be(BluetoothRole::Controls(AppIdentity::default())),
            Key::Right => {
                let nobody = AppIdentity { pairing: Pairing::Open, ..AppIdentity::default() };
                bluetooth.be(BluetoothRole::Serial(nobody))
            }
            Key::Up => bluetooth.forget(),
            _ => bluetooth.beacon(&beacon(2, 0)),
        });
    }

    fn news(&mut self, news: News<'_>, _with: &mut With<'_>) {
        if let News::Ended(part, ending) = news {
            self.ended.push((part, ending));
        }
    }

    fn wakes(&self) -> Option<u32> {
        self.wakes
    }

    fn wake(&mut self, with: &mut With<'_>) {
        self.wakes = None;
        self.said.push(with.hardware.bluetooth().beacon(&beacon(1, 1)));
    }
}

#[test]
fn a_beacon_takes_a_key_and_says_something_else_without_one() {
    let mut stage = stage::<Weather>();
    let no_key = Err(Refusal::NotAllowed(Ban::Key));
    stage.press(Key::Ok);
    stage.wait(1500);
    assert_eq!(stage.done().last().map(|done| &done.act), Some(&Act::Beacon(beacon(1, 1))));
    // Down does not say on the picture that it sends.
    stage.press(Key::Down);
    assert_eq!(stage.app().0.said, [no_key, Ok(()), Ok(()), no_key]);
    stage.press(Key::Back);
    assert_eq!(stage.app().0.ended, [(Part::Beacon, Ending::Stopped)]);
    assert!(!stage.uses(Part::Beacon) && !stage.has_left());
}

#[test]
fn a_beacon_goes_out_beside_a_keyboard_and_not_under_the_lock() {
    let mut stage = stage::<Weather>();
    stage.press(Key::Ok);
    stage.press(Key::Left);
    assert!(stage.uses(Part::Beacon) && stage.uses(Part::Bluetooth));
    assert!(stage.news(News::Connected(Part::Bluetooth, true)));
    assert!(stage.news(News::Lamps(Lamps::default())));
    stage.lock();
    stage.wait(100);
    assert!(!stage.uses(Part::Beacon) && !stage.uses(Part::Bluetooth));
}

#[test]
fn to_forget_ends_what_the_app_is() {
    let mut stage = stage::<Weather>();
    stage.press(Key::Right);
    assert_eq!(stage.app().0.said.last(), Some(&Err(Refusal::NotPossible)));
    stage.press(Key::Left);
    assert!(stage.news(News::Connected(Part::Bluetooth, true)));
    stage.press(Key::Up);
    assert!(!stage.uses(Part::Bluetooth));
    assert_eq!(stage.app().0.said.last(), Some(&Ok(())));
    assert_eq!(stage.done().last().map(|done| &done.act), Some(&Act::Forgets));
}
