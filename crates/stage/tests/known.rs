// SPDX-License-Identifier: GPL-3.0-only

//! What an app reads about the device, and that it hears of a card that comes and goes.

mod common;
#[path = "common/plain.rs"]
mod plain;

use oxiflipper_design::{HOLD, Key};
use oxiflipper_kit::{Card, Change, Fact, Pin, Right, Rights, SerialPort, With};
use oxiflipper_stage::Slot;
use plain::{Does, stage};

/// Reads all of it with each key, and the card each time that it is another one.
struct Curious {
    chip: Option<String>,
    version: Option<String>,
    millivolts: Option<u16>,
    gps: SerialPort,
    nrf24: Pin,
    cards: Vec<bool>,
}

impl Does for Curious {
    const RIGHTS: Rights = Rights::NONE.with(Right::Identity);

    fn open(with: &mut With<'_>) -> Self {
        let mut new = Self {
            chip: None,
            version: None,
            millivolts: None,
            gps: SerialPort::Main,
            nrf24: Pin::A4,
            cards: Vec::new(),
        };
        new.key(Key::Up, with);
        new
    }

    fn key(&mut self, _key: Key, with: &mut With<'_>) {
        let mut read = |fact| with.device.fact(fact).map(|text| text.as_str().to_owned());
        (self.chip, self.version) = (read(Fact::Chip), read(Fact::Version));
        self.millivolts = with.device.battery_details().map(|details| details.millivolts);
        let modules = with.device.modules();
        (self.gps, self.nrf24) = (modules.gps, modules.nrf24);
    }

    fn card_changed(&mut self, with: &mut With<'_>) -> Change {
        self.cards.push(with.files.size("a.txt").is_ok());
        Change::Progress
    }
}

#[test]
fn which_device_it_is_takes_a_right_and_the_rest_does_not() {
    let mut stage = stage::<Curious>();
    assert!(stage.app().0.chip.is_some() && stage.app().0.version.is_some());
    stage.allow(Rights::NONE);
    stage.change_body(|body| {
        body.details = None;
        (body.modules.gps, body.modules.nrf24) = (SerialPort::Second, Pin::C3);
    });
    stage.press(Key::Up);
    let app = &stage.app().0;
    assert_eq!((app.chip.is_some(), app.version.is_some(), app.millivolts), (false, true, None));
    assert_eq!((app.gps, app.nrf24), (SerialPort::Second, Pin::C3));
}

#[test]
fn an_app_hears_of_the_card_also_under_the_panel() {
    let mut stage = stage::<Curious>();
    stage.put_card(Slot::new(Card::In(&[("a.txt", "1")])));
    stage.hold(Key::Back, HOLD + 10);
    let panel = stage.draw();
    stage.put_card(Slot::new(Card::Out));
    assert!(stage.draw() == panel, "nothing of it is seen");
    assert_eq!(stage.app().0.cards, [true, false]);
}
