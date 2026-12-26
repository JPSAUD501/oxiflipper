// SPDX-License-Identifier: GPL-3.0-only

//! The settings of the device and of all areas, in the store and back.

use std::iter;

use oxiflipper_catalog::{Options, System};
use oxiflipper_choices::{Choices, NAME, longest};
use oxiflipper_design::{Key, Turn};
use oxiflipper_pretend::Store;
use oxiflipper_ui::{Language, Settings, Shell, options::Kind};

type Values = Vec<(String, String)>;

fn new() -> Shell<System> {
    Shell::new(System::default(), Settings { sound: Some(true), ..Settings::new(Language::English, Turn::Landscape) })
}

fn values(shell: &Shell<System>) -> Values {
    let mut values = Values::new();
    shell.each_setting(&mut |group, setting| values.push((format!("{group}.{}", setting.key), setting.now.to_owned())));
    values
}

/// What the store has after the person chose this, and a restart later the same is there.
fn length_of(chosen: &Values) -> usize {
    let store = Store::default();
    let mut shell = new();
    let choices = Choices::new(&store);
    chosen.iter().for_each(|(name, value)| shell.bring_back(name, value));
    let there = values(&shell);
    let refused: Vec<_> = chosen.iter().filter(|one| !there.contains(one)).collect();
    assert!(refused.is_empty(), "{refused:?}");
    shell.down(Key::Up, 0);
    shell.up(Key::Up, 50);
    shell.tick(5000);
    choices.turn(&mut shell, &store, None).expect("there is room");
    let mut again = new();
    Choices::bring_back(&mut again, &store);
    assert_eq!(values(&again), values(&shell));
    store.get(NAME).map_or(0, |kept| kept.len())
}

#[test]
fn every_value_of_every_setting_comes_back_and_all_of_them_have_room() {
    let mut kinds = Vec::new();
    new().each_setting(&mut |group, setting| {
        let values: Vec<String> = match setting.kind {
            Kind::Switch => vec!["on".into(), "off".into()],
            Kind::Choice(give) => (0..).map_while(give).map(|(key, _)| key.to_owned()).collect(),
            // An alarm is a number too, with a hundred thousand of them.
            Kind::Number { least, most, step } => {
                let apart = step as usize * ((most - least) / step / 40).max(1) as usize;
                (least..=most).step_by(apart).chain([most]).map(|number| number.to_string()).collect()
            }
            Kind::Text { most } => vec!["é".repeat(most / 2), "1".repeat(most), String::new()],
            Kind::Color => vec!["#00FF80".into(), "#FFFFFF".into()],
        };
        kinds.push((format!("{group}.{}", setting.key), values));
    });
    // Some take less than their kind says: a frequency is in a band, and a number of a device has only digits.
    let mut shell = new();
    for (name, values) in &mut kinds {
        values.retain(|value| {
            shell.bring_back(name, value);
            self::values(&shell).contains(&(name.clone(), value.clone()))
        });
        assert!(values.len() > 1, "{name}");
    }
    let rounds = kinds.iter().map(|(_, values)| values.len()).max().expect("there are settings");
    let longest_now = (0..rounds)
        .map(|round| {
            length_of(
                &kinds.iter().map(|(name, values)| (name.clone(), values[round % values.len()].clone())).collect(),
            )
        })
        .chain(iter::once(0))
        .max();
    let most = longest::<Options>();
    assert!(longest_now.is_some_and(|length| length <= most), "{longest_now:?} of {most}");
}
