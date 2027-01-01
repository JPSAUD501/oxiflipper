// SPDX-License-Identifier: GPL-3.0-only

//! What there is of the settings while no card is in the device, and the way from there to all of them.

use oxiflipper_design::{Key, Text, Turn};
use oxiflipper_pretend::Small;
use oxiflipper_ui::{Code, Language, SdCard, Target};

use crate::device::{Device, System};

/// Long enough for what comes from the card, for a question that wants to be read first, and for what leaves by itself.
const SEEN: u32 = 2_500;

struct Stage {
    device: Device,
    memory: Small,
}

impl Stage {
    /// On the first screen, where this place is the only favorite.
    fn at(place: &str) -> Self {
        let mut device = Device::new(System::default(), Turn::Landscape, Language::English);
        device.shell.favorites.fill([Target::Place(Text::of(place))].into_iter());
        let memory = device.shell.app().memory().clone();
        memory.most_codes(1);
        let mut stage = Self { device, memory };
        stage.has_card(false);
        stage
    }

    fn has_card(&mut self, has_card: bool) {
        self.memory.has_card(has_card);
        let card = if has_card { SdCard::Ready { serial: 1, has_trash: false } } else { SdCard::Missing };
        self.device.shell.sd_card(card);
        self.wait(SEEN);
    }

    fn wait(&mut self, milliseconds: u32) {
        let Self { device, memory } = self;
        let mut code = |device: &mut Device| {
            if let Some(how) = memory.news(device.now) {
                device.shell.arrived(how);
            }
        };
        device.wait_and(milliseconds, &mut code);
    }

    fn press(&mut self, key: Key) {
        self.device.press_for(key, 50, &mut |_| {});
        self.wait(SEEN);
    }

    fn select(&mut self, row: &str) {
        for _ in 0..self.device.rows().len() {
            if self.device.selected() == row {
                return;
            }
            self.press(Key::Down);
        }
        panic!("{row} is not there: {:?}", self.device.rows());
    }
}

#[test]
fn what_needs_no_card_works_without_one() {
    let mut stage = Stage::at("settings");
    stage.press(Key::Ok);
    assert_eq!(stage.device.screen(), "settings.plain");
    let light = stage.device.shell.settings.display.light.get();
    stage.press(Key::Left);
    assert!(stage.device.shell.settings.display.light.get() < light);

    stage.select("Passcode");
    stage.press(Key::Ok);
    stage.press(Key::Ok);
    let steps = [Key::Up, Key::Down, Key::Left, Key::Right, Key::Up, Key::Ok];
    for key in steps.into_iter().chain(steps) {
        stage.press(key);
    }
    assert_eq!(stage.device.screen(), "settings.lock.passcode.done");
    assert!(stage.device.shell.settings.code == Code::new(&steps));
    stage.press(Key::Ok);

    stage.select("Remove passcode");
    stage.press(Key::Ok);
    steps.into_iter().for_each(|key| stage.press(key));
    assert!(stage.device.shell.settings.code.is_none());
    assert_eq!(stage.device.screen(), "settings.plain", "it leaves by itself");
}

#[test]
fn a_page_that_needs_the_card_says_so() {
    let mut stage = Stage::at("settings.alarms");
    stage.press(Key::Ok);
    assert_eq!(stage.device.screen(), "opening.no-card");
}

#[test]
fn all_settings_are_there_once_the_card_is() {
    let mut stage = Stage::at("settings.language");
    stage.press(Key::Ok);
    assert_eq!((stage.device.screen().as_str(), stage.device.selected().as_str()), ("settings.plain", "Language"));
    stage.has_card(true);
    stage.select("All settings");
    stage.press(Key::Ok);
    assert_eq!(stage.device.screen(), "settings");
    stage.press(Key::Back);
    assert_eq!(stage.device.screen(), "home.favorites");
}
