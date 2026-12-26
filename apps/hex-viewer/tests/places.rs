// SPDX-License-Identifier: GPL-3.0-only

//! Where a percentage leads, against Momentum's app.

use oxiflipper_hex_viewer::part_at;

/// It counts in a `float`, which has 24 bits: past that it is a row off now and then.
const EXACT: u32 = 1 << 24;

#[test]
fn a_part_of_the_file_is_where_momentum_goes() {
    for case in oxiflipper_golden::open("apps/hex_viewer").cases() {
        let number = |key| case.get(key).parse::<u32>().expect("a number");
        let (size, first) = (number("size"), number("first"));
        let percent = case.get("percent").parse().expect("a number");
        let ours = part_at(percent, size, 4);
        let off = if size > EXACT { 4 } else { 0 };
        assert!(ours.abs_diff(first) <= off, "{}: {ours} is not {first}", case.name());
    }
}
