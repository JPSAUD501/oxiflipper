// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::Key;
use oxiflipper_kit::Step;

/// The steps of a scene by their first letters, because a drawing takes many: `u`, `d`, `l` and `r` for the arrows, `o`
/// for OK, `h` for a held OK, and `b` for Back. A space is there to be read.
#[macro_export]
macro_rules! keys {
    ($keys:expr) => {
        &const { $crate::steps::<{ $keys.len() }>($keys) }
    };
}

#[doc(hidden)]
pub const fn steps<const COUNT: usize>(keys: &str) -> [Step; COUNT] {
    let mut steps = [Step::Wait(0); COUNT];
    let mut at = 0;
    while at < COUNT {
        steps[at] = match keys.as_bytes()[at] {
            b'u' => Step::Press(Key::Up),
            b'd' => Step::Press(Key::Down),
            b'l' => Step::Press(Key::Left),
            b'r' => Step::Press(Key::Right),
            b'o' => Step::Press(Key::Ok),
            b'h' => Step::Hold(Key::Ok),
            b'b' => Step::Press(Key::Back),
            b' ' => Step::Wait(0),
            _ => panic!("no key has this letter"),
        };
        at += 1;
    }
    steps
}
