// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::{Key, Turn};
use oxiflipper_kit::{Battery, Card, Language, Rgb};
use oxiflipper_nightstand::Nightstand;
use oxiflipper_stage::{Body, Slot, Stage};

const EMBER: Option<Rgb> = Some(Rgb::new(15, 0, 0));

fn stage(slot: Slot) -> Stage<Nightstand> {
    let charging = Body::new(Battery { percent: Some(40), is_charging: true }, Vec::new());
    Stage::with_body(slot, charging, Language::English, Turn::Landscape)
}

#[test]
fn a_held_key_makes_the_display_dark_and_the_light_only_comes_when_it_is_asked_for() {
    let mut stage = stage(Slot::new(Card::In(&[])));
    // Nothing says in the night that the battery charges.
    assert_eq!((stage.backlight(), stage.light()), (Some(100), Some(Rgb::BLACK)));
    stage.press(Key::Down);
    assert_eq!(stage.backlight(), Some(95));
    stage.hold(Key::Down, 10_000);
    assert_eq!((stage.backlight(), stage.light()), (Some(0), Some(Rgb::BLACK)));
    stage.press(Key::Down);
    assert_eq!((stage.backlight(), stage.light()), (Some(0), EMBER));
    stage.press(Key::Down);
    assert_eq!(stage.light(), Some(Rgb::BLACK));
    stage.press(Key::Down);
    stage.press(Key::Up);
    assert_eq!((stage.backlight(), stage.light()), (Some(5), Some(Rgb::BLACK)));
}

#[test]
fn the_brightness_is_there_the_next_night_but_never_dark() {
    for (held, next) in [(false, 95), (true, 5)] {
        let mut before = stage(Slot::new(Card::In(&[])));
        if held {
            before.hold(Key::Down, 10_000);
        } else {
            before.press(Key::Down);
        }
        before.press(Key::Back);
        assert!(before.has_left());
        assert_eq!(stage(before.slot().clone()).backlight(), Some(next));
    }
}
