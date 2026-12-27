// SPDX-License-Identifier: GPL-3.0-only

//! Touch keys, against what Momentum answers, its sources and documentation, and the datasheets of the keys.

mod asking;
mod bus;
mod chip;
mod files;
mod keys;
mod memory;
mod pulses;
mod recorded;
#[path = "../shared/mod.rs"]
mod shared;
mod slave;
mod wire;
mod writing;

use oxiflipper_ibutton::Rom;

/// A key with this family and the right check.
fn rom(family: u8, serial: [u8; 6]) -> Rom {
    let [a, b, c, d, e, f] = serial;
    Rom([family, a, b, c, d, e, f, 0]).corrected()
}

/// Something that is different everywhere in a memory of this size.
fn pattern(size: usize) -> Vec<u8> {
    (0..size).map(|at| (at * 7 + at / 32) as u8).collect()
}
