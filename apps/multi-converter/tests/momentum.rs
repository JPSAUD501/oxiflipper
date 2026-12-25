// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::{Key, Turn};
use oxiflipper_kit::{Card, Language};
use oxiflipper_multi_converter::{
    BITS, MultiConverter,
    unit::{BelowAbsoluteZero, Unit},
};
use oxiflipper_stage::{Slot, Stage};

#[test]
fn a_unit_comes_to_the_same() {
    for case in oxiflipper_golden::open("apps/multi-converter").cases() {
        let (from, to) = case.get("units").split_once(' ').expect("two of them");
        let (from, to) = (Unit::find(from).expect("a unit"), Unit::find(to).expect("a unit"));
        let (typed, shows) = (case.get("typed"), String::from_utf8(case.quoted("shows")).expect("a text"));
        if let (Unit::Base(from), Unit::Base(to)) = (from, to) {
            let ours = to.text(from.read(typed, BITS).expect("it fits")).as_str().replace(' ', "");
            // It shows nothing for 0.
            assert_eq!(ours, if shows.is_empty() { "0" } else { shows.as_str() }, "{case:?}");
            continue;
        }
        let typed: f64 = typed.parse().expect("a number");
        let theirs: f64 = shows.parse().expect("a number");
        let ours = match from.convert(typed, to) {
            Ok(ours) => ours,
            Err(BelowAbsoluteZero) => {
                // It goes on as if there were such a thing.
                assert_eq!(to.convert(theirs, Unit::Kelvin), Err(BelowAbsoluteZero), "{case:?}");
                continue;
            }
        };
        if ours >= 1e9 {
            // It cuts these before the point, so 40769.51 km are 407695117 cm there, and ten times as many here.
            assert!(theirs < 1e9, "{ours}, {case:?}");
            continue;
        }
        // It cuts the result to nine letters, reads what is typed with seven digits, and has a mile of 1609.344006 m.
        let decimals = shows.split_once('.').map_or(0, |(_, decimals)| decimals.len() as i32);
        let near = 1.1 * 10_f64.powi(-decimals) + 1.5e-7 * (typed.abs() + ours.abs());
        assert!((ours - theirs).abs() <= near, "{ours}, {case:?}");
    }
}

#[test]
fn a_definition_is_exact() {
    use Unit::{Celsius, Centimeter, Degree, Fahrenheit, Foot, Inch, Kelvin, Kilometer, Mile, Radian};
    for (value, from, to, result) in [
        (1.0, Mile, Kilometer, 1.609344),
        (1.0, Mile, Foot, 5280.0),
        (1.0, Foot, Inch, 12.0),
        (100.0, Inch, Centimeter, 254.0),
        (180.0, Degree, Radian, core::f64::consts::PI),
        (-40.0, Celsius, Fahrenheit, -40.0),
        (0.0, Kelvin, Fahrenheit, -459.67),
        (-459.67, Fahrenheit, Kelvin, 0.0),
    ] {
        let ours = from.convert(value, to).expect("there is such a thing");
        assert!((ours - result).abs() <= 1e-14 * result.abs(), "{value} {from:?} is {ours} {to:?}, not {result}");
    }
    let colder = [(-273.16, Celsius, Fahrenheit), (-459.68, Fahrenheit, Kelvin), (-0.01, Kelvin, Celsius)];
    assert_eq!(colder.map(|(value, from, to)| from.convert(value, to)), [Err(BelowAbsoluteZero); 3]);
}

fn open(last: &str) -> Stage<MultiConverter> {
    let mut slot = Slot::new(Card::In(&[]));
    slot.put("last.txt", file(last).as_bytes());
    Stage::new(slot, Language::English, Turn::Landscape)
}

fn file(last: &str) -> String {
    format!("Filetype: Oxiflipper Calculator Last\nVersion: 1\nLast: {last}\n")
}

/// From the 7 with numbers, and from the 7 with bases.
const SWAP_NUMBERS: [Key; 3] = [Key::Left, Key::Left, Key::Ok];
const SWAP_BASES: [Key; 4] = [Key::Down, Key::Right, Key::Left, Key::Ok];
/// To the kind of a number, one further, and one back.
const ANGLE: [Key; 7] = [Key::Up, Key::Left, Key::Left, Key::Ok, Key::Up, Key::Right, Key::Back];
const ANGLE_AND_BACK: [Key; 8] = [Key::Up, Key::Left, Key::Left, Key::Ok, Key::Up, Key::Right, Key::Left, Key::Back];

#[test]
fn other_units_keep_the_digits_of_a_number_and_the_worth_of_one_in_a_base() {
    for (before, keys, after) in [
        ("km mi 42.195", SWAP_NUMBERS.as_slice(), "mi km 42.195"),
        ("C F -40.5", &SWAP_NUMBERS, "F C -40.5"),
        ("HEX BIN FF", &SWAP_BASES, "BIN HEX 11111111"),
        // Another kind has another number, but only once the person stays there.
        ("km mi 42.195", &ANGLE, "deg rad"),
        ("km mi 42.195", &ANGLE_AND_BACK, "km mi 42.195"),
        // Someone wrote on the card what no key gives.
        ("km C 5", &[Key::Ok], "DEC HEX 7"),
        ("BIN DEC 102", &[Key::Ok], "DEC HEX 7"),
    ] {
        let mut stage = open(before);
        keys.iter().for_each(|key| stage.press(*key));
        stage.press(Key::Back);
        assert!(stage.has_left());
        assert_eq!(stage.slot().text("last.txt"), Some(file(after).as_str()), "{before}");
    }
}
