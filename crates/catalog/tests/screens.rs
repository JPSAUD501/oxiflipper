// SPDX-License-Identifier: GPL-3.0-only

//! What holds for every screen of every area. An area is in here from the day it has a scene.

use std::collections::HashSet;

use oxiflipper_catalog::System;
use oxiflipper_design::{Fit, HOLD, Key, Takes, Turn};
use oxiflipper_gallery::Child;
use oxiflipper_protocol::oxi::{ScreenAction, ScreenContent};
use oxiflipper_ui::{Language, Settings, Shell};

mod device;

use device::Device;

/// The same, when it has been there for a moment and nothing on it moves.
fn each_scene(mut give: impl FnMut(&str, Device)) {
    each_new_scene(|name, mut device| {
        device.wait_and(500, &mut |_| {});
        give(name, device);
    });
}

/// Gives each scene in each way to hold the device and in each language, with what to call it.
fn each_new_scene(mut give: impl FnMut(&str, Device)) {
    for turn in Turn::ALL {
        for language in Language::ALL {
            System::scenes(&mut |words, system| {
                let mut device = Device::new(system, turn, language);
                let name = format!("{} {words}, {turn:?}, {language:?}", device.screen());
                give(&name, device);
            });
        }
    }
}

fn press(device: &mut Device, key: Key) {
    device.press_for(key, 50, &mut |_| {});
}

#[test]
fn all_that_we_say_can_be_read() {
    let mut broken = Vec::new();
    each_scene(|name, device| {
        // A name that is not ours may be shortened.
        if device.shell.draw().fit() == Fit::Broken {
            broken.push(name.to_owned());
        }
    });
    assert!(broken.is_empty(), "{broken:#?}");
}

#[test]
fn each_screen_has_a_name_that_no_other_one_has() {
    let mut names = HashSet::new();
    System::scenes(&mut |words, system| {
        let mut device = Device::new(system, Turn::Landscape, Language::English);
        let name = (device.screen(), words);
        assert!(names.insert(name.clone()), "there are two of {name:?}");
        let is_known = System::cards().any(|card| {
            name.0.strip_prefix(card.name).is_some_and(|screen| screen.is_empty() || screen.starts_with('.'))
        });
        assert!(is_known, "{name:?} is of no area");
    });
}

#[test]
fn what_an_area_offers_opens_by_its_name() {
    for card in System::cards() {
        for entry in card.entries {
            let mut device = Device::new(System::default(), Turn::Landscape, Language::English);
            let name = format!("{}.{}", card.name, entry.name);
            assert!(device.shell.open(&name, None).is_ok(), "{name}");
            assert_eq!(device.screen(), name);
        }
    }
}

/// What a program is told that OK does is what OK does.
#[test]
fn a_program_reads_what_the_person_sees() {
    each_scene(|name, mut device| {
        let frame = device.shell.draw();
        let look = device.shell.look(0);
        let told = look.lend(|screen| {
            // The key OK of a pad is a row too.
            let of_rows = match screen.content {
                ScreenContent::Rows(rows) => {
                    rows.rows.iter().find(|row| row.is_selected || row.value == "OK").and_then(|row| row.ok)
                }
                _ => None,
            };
            of_rows.or(screen.ok).map(|ScreenAction { is_held, sends, .. }| (is_held, sends))
        });
        // The keyboard says what its own keys do.
        let seen =
            frame.takes().zip(frame.meaning(Key::Ok)).map(|(takes, meaning)| (takes == Takes::Hold, meaning.sends));
        assert_eq!(told, seen, "{name}");
    });
}

#[test]
fn a_program_can_choose_whatever_it_reads() {
    let mut nodes = Vec::new();
    System::scenes(&mut |_, system| {
        let mut device = Device::new(system, Turn::Landscape, Language::English);
        nodes.push(device.shell.look(0).lend(|screen| match screen.content {
            ScreenContent::Rows(rows) => rows.rows.iter().map(|row| row.node).filter(|node| *node != 0).collect(),
            _ => Vec::new(),
        }));
    });
    for (at, nodes) in nodes.into_iter().enumerate() {
        for node in nodes {
            let mut scene = 0;
            System::scenes(&mut |words, system| {
                if scene == at {
                    let mut device = Device::new(system, Turn::Landscape, Language::English);
                    let look = device.shell.look(0);
                    let done = device.shell.choose(look.revision(), node);
                    assert_eq!(done, Ok(()), "{} {words}, {node}", look.name());
                }
                scene += 1;
            });
        }
    }
}

#[test]
fn back_leads_out_of_every_screen() {
    const MOST: usize = 6;
    each_scene(|name, mut device| {
        for _ in 0..MOST {
            press(&mut device, Key::Back);
        }
        assert_eq!(device.screen(), "home.dolphin", "{name}");
    });
}

#[test]
fn no_way_through_it_leads_to_words_that_cannot_be_read() {
    let mut child = Child::new(1);
    each_new_scene(|name, device| child.play(device.shell, name));
}

/// With a real row, which goes past the other hand on the way to portrait.
#[test]
fn turning_it_back_keeps_the_hand_that_holds_it() {
    let turn = |device: &mut Device| {
        device.press_for(Key::Back, HOLD, &mut |_| {});
        press(device, Key::Down);
        press(device, Key::Ok);
        device.shell.settings.turn
    };
    // A key that stays down for long is still only one step.
    for (hand, key, steps, length) in [
        (Turn::Landscape, Key::Ok, 2, 50),
        (Turn::Landscape, Key::Right, 2, 900),
        (Turn::Landscape, Key::Left, 1, 50),
        (Turn::LeftHanded, Key::Ok, 1, 50),
        (Turn::LeftHanded, Key::Left, 2, 900),
    ] {
        let mut device = Device::new(System::default(), hand, Language::English);
        device.shell.settings.is_left_handed = hand == Turn::LeftHanded;
        [Key::Ok, Key::Up, Key::Ok, Key::Down].into_iter().for_each(|key| press(&mut device, key));
        assert_eq!(device.screen(), "settings");
        (0..steps).for_each(|_| device.press_for(key, length, &mut |_| {}));
        assert!(device.shell.settings.turn == Turn::Portrait, "{key:?} {steps}");
        let turns = [turn(&mut device), turn(&mut device), turn(&mut device)];
        assert_eq!(turns, [hand, Turn::Portrait, hand], "{key:?} {steps}");
    }
}

#[test]
fn the_back_that_stops_a_program_does_not_leave_the_screen_too() {
    let mut device = Device::new(System::default(), Turn::Landscape, Language::English);
    assert_eq!(device.shell.open("settings.about", None), Ok(()));
    press(&mut device, Key::Back);
    assert_eq!(device.screen(), "settings.about");
    press(&mut device, Key::Back);
    assert_eq!(device.screen(), "settings");
}

/// The settings of the areas and of the device, as whoever keeps them in a file goes through them.
#[test]
fn every_setting_can_be_given_back_as_it_was_read() {
    let mut system = System::default();
    let mut kept = Vec::new();
    system.options.each(&mut |area, key, now| kept.push((format!("{area}.{key}"), now)));
    assert!(!kept.is_empty());
    for (name, now) in kept {
        assert!(system.options.set(&name, now), "{name} is {now}");
        assert!(!system.options.set(&name, "none of them"), "{name}");
    }
    let shell: Shell<System> = Device::new(system, Turn::Landscape, Language::Portuguese).shell;
    let mut settings: Settings = shell.settings;
    let mut kept = Vec::new();
    oxiflipper_ui::Options::each(&settings, &mut |key, now| kept.push((key, now)));
    for (key, now) in kept {
        assert!(oxiflipper_ui::Options::set(&mut settings, key, now), "{key} is {now}");
    }
}
