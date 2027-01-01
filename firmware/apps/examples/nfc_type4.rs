// SPDX-License-Identifier: GPL-3.0-only

//! Reads tags of Type 4, and is each of them. It is for `firmware/examples/app_nfc_test.rs`.

#![no_std]

use oxiflipper_firmware_apps::app;
use oxiflipper_kit::Family;
use oxiflipper_kit_nfc::families;

#[path = "parts/reads.rs"]
mod reads;

app!(nfc_type4, reads::Reads);

const ID: &str = "nfc_type4";
const FAMILIES: u16 = families(&[Family::Type4]);
