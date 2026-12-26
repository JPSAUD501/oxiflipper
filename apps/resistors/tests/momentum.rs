// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::{Key, Turn};
use oxiflipper_kit::{Card, Language};
use oxiflipper_resistors::{
    Resistors,
    band::{Color, Colors, Count, Role},
};
use oxiflipper_stage::{Slot, Stage};

#[test]
fn a_resistor_is_worth_the_same() {
    let mut other_tolerances = Vec::new();
    let golden = oxiflipper_golden::open("apps/resistors");
    for case in golden.cases() {
        let bands: usize = case.get("bands").parse().expect("a number");
        let count = Count::ALL.into_iter().find(|count| count.bands() == bands).expect("3 to 6");
        let mut colors = Colors {
            digits: [Color::Black; 3],
            multiplier: Color::Black,
            tolerance: Color::Gold,
            coefficient: Color::Brown,
        };
        for (role, color) in count.roles().iter().zip(case.get("colors").split(' ')) {
            *colors.of_mut(*role) = Color::ALL[color.parse::<usize>().expect("a number")];
        }
        let value = String::from_utf8(case.quoted("value")).expect("a text");
        let (number, power) = value.split_once("x 10^").expect("a number and its power");
        assert_eq!(number.trim().parse(), Ok(colors.number(count)), "{case:?}");
        assert_eq!(power.parse(), Ok(colors.multiplier.power()), "{case:?}");

        let (ours, theirs) = (colors.tolerance(count), case.get("tolerance").trim_end_matches('%'));
        if theirs == "-" {
            // It says nothing without a band. That means 20%.
            assert_eq!(ours, "20");
        } else if ours != theirs && !other_tolerances.contains(&(colors.tolerance, theirs)) {
            other_tolerances.push((colors.tolerance, theirs));
        }
        assert_eq!(colors.coefficient(count).unwrap_or("-"), case.get("coefficient"), "{case:?}");
    }
    // What it has for these is from no edition of IEC 60062, except for gray, which was 0.05% before the one of 2016.
    assert_eq!(other_tolerances, [(Color::Orange, "3"), (Color::Yellow, "4"), (Color::Gray, "0.05")]);
}

#[test]
fn a_band_only_takes_the_colors_that_say_something_there() {
    for role in Count::Six.roles() {
        let mut color = Color::Brown;
        let mut seen = vec![];
        while !seen.contains(&color) {
            assert!(role.takes(color));
            seen.push(color);
            assert_eq!(role.step(role.step(color, true), false), color);
            color = role.step(color, true);
        }
        assert_eq!(seen.len(), Color::ALL.into_iter().filter(|color| role.takes(*color)).count(), "{role:?}");
    }
    assert!(!Role::Digit(0).takes(Color::Gold));
}

#[test]
fn the_colors_are_there_the_next_time() {
    let mut stage: Stage<Resistors> = Stage::new(Slot::new(Card::In(&[])), Language::English, Turn::Landscape);
    // Six bands, and the last is red.
    [Key::Down, Key::Down, Key::Ok, Key::Left, Key::Up].iter().for_each(|key| stage.press(*key));
    [Key::Back, Key::Back].iter().for_each(|key| stage.press(*key));
    assert!(stage.has_left());
    let last = "Filetype: Oxiflipper Calculator Last\nVersion: 1\nLast: 6 Ye Vi Bk Re Go Re\n";
    assert_eq!(stage.slot().text("last.txt"), Some(last));
}
