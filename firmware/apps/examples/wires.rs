// SPDX-License-Identifier: GPL-3.0-only

//! Uses the pins and all the buses on them, for `firmware/examples/wires_test.rs`.

#![no_std]

use oxiflipper_firmware_apps::app;

#[path = "parts/wires.rs"]
mod wires;

app!(wires, wires::Wires<false>);
