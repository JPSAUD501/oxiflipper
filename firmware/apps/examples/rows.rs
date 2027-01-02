// SPDX-License-Identifier: GPL-3.0-only

//! Has the longest rows of pulses and of bits that a pin takes, for `firmware/examples/wires_test.rs`.

#![no_std]

use oxiflipper_firmware_apps::app;

#[path = "parts/wires.rs"]
mod wires;

app!(rows, wires::Wires<true>);
