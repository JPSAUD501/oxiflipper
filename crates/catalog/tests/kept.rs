// SPDX-License-Identifier: GPL-3.0-only

//! The settings of the device and of all areas, in the store and back.

use std::iter;

use oxiflipper_catalog::Options;
use oxiflipper_choices::{Choices, NAME, longest};
use oxiflipper_design::{Key, Turn};
use oxiflipper_pretend::{Heap, Store};
use oxiflipper_ui::{Language, Settings, Shell, options::Kind};

type System = oxiflipper_catalog::System<Heap>;
type Values = Vec<(String, String)>;

fn new() -> Shell<System> {
    Shell::new(System::default(), Settings { sound: Some(true), ..Settings::new(Language::English, Turn::Landscape) })
}

fn values(shell: &Shell<System>) -> Values {
    let mut values = Values::new();
    shell.each_setting(&mut |group, setting| values.push((format!("{group}.{}", setting.key), setting.now.to_owned())));
    values
}

fn takes(name: &str, value: &str) -> bool {
    let mut shell = new();
    shell.bring_back(name, value);
    values(&shell).contains(&(name.to_owned(), value.to_owned()))
}

/// What the store has after the person chose this, and a restart later the same is there.
fn length_of(chosen: &Values) -> usize {
    let store = Store::default();
    let mut shell = new();
    let choices = Choices::new(&store);
    chosen.iter().for_each(|(name, value)| shell.bring_back(name, value));
    let there = values(&shell);
    let lost: Vec<_> = chosen.iter().filter(|one| !there.contains(one)).collect();
    assert!(lost.is_empty(), "{lost:?}");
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
        let mut values: Vec<String> = match setting.kind {
            Kind::Switch => vec!["on".into(), "off".into()],
            Kind::Choice(names) => names.iter().map(str::to_owned).collect(),
            Kind::Number { least, most, step } => {
                let some = ((most - least) / step / 50).max(7);
                (least..=most).step_by((step * some) as usize).chain([most]).map(|number| number.to_string()).collect()
            }
            Kind::Text { most, .. } => vec!["é".repeat(most / 2), "a".repeat(most), "0".repeat(most), String::new()],
            Kind::Color => vec!["#00FF80".into(), "#FFFFFF".into()],
        };
        // Not every number is a frequency that the chip has, and not every text is a name or an address.
        values.retain(|value| takes(&format!("{group}.{}", setting.key), value));
        assert!(!values.is_empty(), "{group}.{}", setting.key);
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

/// An older version can have kept them in another order, and a later one can have kept what this one does not know.
#[test]
fn settings_come_back_in_any_order() {
    let (store, mut shell) = (Store::default(), new());
    let choices = Choices::new(&store);
    let mut switches = Vec::new();
    shell.each_setting(&mut |group, setting| {
        if let Kind::Switch = setting.kind {
            let other = if setting.now == "on" { "off" } else { "on" };
            switches.push((format!("{group}.{}", setting.key), other));
        }
    });
    switches.iter().for_each(|(name, other)| shell.bring_back(name, other));
    shell.down(Key::Up, 0);
    shell.up(Key::Up, 50);
    shell.tick(5000);
    choices.turn(&mut shell, &store, None).expect("there is room");
    let kept = store.get(NAME).expect("it is kept");
    let (form, records) = kept.split_first().expect("it begins with its form");
    let mut backwards = vec![*form];
    // A switch has nothing after the number of its name and what it is.
    for record in records.rchunks(4) {
        backwards.extend([0, 0, 0, record[3]]);
        backwards.extend(record);
    }
    store.put(NAME, backwards);
    let mut again = new();
    Choices::bring_back(&mut again, &store);
    assert_eq!(values(&again), values(&shell));
}
