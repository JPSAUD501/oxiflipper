// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::{Hsv, Rgb};
use oxiflipper_golden::open;

#[test]
fn colors_have_the_numbers_of_momentum() {
    for case in open("toolbox/colors").cases() {
        for color in case.all("color") {
            let numbers: Vec<u8> = color.split(' ').map(|number| number.parse().expect("a byte")).collect();
            let [one, two, three, hue, strength, level, red, green, blue] = numbers[..] else { panic!("{color}") };
            let asked = Rgb { red: one, green: two, blue: three };
            assert_eq!(Hsv::from(asked), Hsv { hue, strength, level }, "{asked:?}");
            let asked = Hsv { hue: one, strength: two, level: three };
            assert_eq!(Rgb::from(asked), Rgb { red, green, blue }, "{asked:?}");
        }
    }
}
