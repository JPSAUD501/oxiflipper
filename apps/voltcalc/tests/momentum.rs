// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::{Key, Turn};
use oxiflipper_kit::{Card, Language};
use oxiflipper_stage::{Slot, Stage};
use oxiflipper_voltcalc::{
    VoltCalc,
    ohm::{Circuit, DividedByZero, Quantity},
};

#[test]
fn the_third_one_comes_to_the_same() {
    use Quantity::{Current, Resistance, Voltage};
    for case in oxiflipper_golden::open("apps/voltcalc").cases() {
        let three =
            |key: &str| case.get(key).split(' ').map(|text| text.parse::<f64>().expect("a number")).collect::<Vec<_>>();
        let known: Vec<_> = [Voltage, Resistance, Current].into_iter().zip(three("typed")).collect();
        let known: Vec<_> = known.into_iter().filter(|(_, value)| *value != 0.0).collect();
        // With all three it does nothing, though 1 V, 2 ohm and 3 A are no circuit. Here there are never three.
        let [one, other] = known[..] else { continue };
        let ours = Circuit::from_two(one, other).expect("none of them is 0");
        let theirs = three("shows");
        for (quantity, theirs) in [Voltage, Resistance, Current].into_iter().zip(theirs) {
            // It rounds to six digits after the point and leaves out the last of them.
            assert!((ours.of(quantity) - theirs).abs() < 1.1e-5, "{ours:?}, {case:?}");
        }
    }
}

#[test]
fn zero_is_a_value_like_any_other() {
    use Quantity::{Current, Resistance, Voltage};
    let circuit = |voltage, current, resistance| Ok(Circuit { voltage, current, resistance });
    assert_eq!(Circuit::from_two((Voltage, 0.0), (Resistance, 50.0)), circuit(0.0, 0.0, 50.0));
    assert_eq!(Circuit::from_two((Current, 0.0), (Resistance, 50.0)), circuit(0.0, 0.0, 50.0));
    assert_eq!(Circuit::from_two((Voltage, 5.0), (Current, 0.0)), Err(DividedByZero));
    assert_eq!(Circuit::from_two((Resistance, 0.0), (Voltage, 5.0)), Err(DividedByZero));
}

fn stage(last: &str) -> Stage<VoltCalc> {
    let mut slot = Slot::new(Card::In(&[]));
    slot.put("last.txt", file(last).as_bytes());
    Stage::new(slot, Language::English, Turn::Landscape)
}

fn file(last: &str) -> String {
    format!("Filetype: Oxiflipper Calculator Last\nVersion: 1\nLast: {last}\n")
}

#[test]
fn the_older_one_gives_way_to_what_is_typed() {
    use Key::{Back, Down, Left, Ok, Right};
    for (before, keys, after) in [
        // On the resistance: 5, and the voltage is what follows.
        ("V 12 I 2", [Down, Down, Ok, Ok, Back, Back].as_slice(), "I 2 R 5"),
        // The same one again only changes itself.
        ("V 12 I 2", &[Ok, Ok, Back, Back], "I 2 V 125"),
        // Nothing was typed, so nothing changes.
        ("V 12 I 2", &[Down, Down, Ok, Back, Back], "V 12 I 2"),
        // Without its last digit it is no longer given.
        ("V 1 I 2", &[Ok, Right, Ok, Back, Back], "I 2"),
        // Leaving while it is typed counts too, as Back does.
        ("V 1 I 2", &[Down, Ok, Left, Ok, Back, Back], "V 1 I 24"),
    ] {
        let mut stage = stage(before);
        keys.iter().for_each(|key| stage.press(*key));
        assert!(stage.has_left());
        assert_eq!(stage.slot().text("last.txt"), Some(file(after).as_str()), "{before} {keys:?}");
    }
}
