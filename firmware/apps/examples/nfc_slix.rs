// SPDX-License-Identifier: GPL-3.0-only

//! Reads tags of ISO 15693, and is each of them. It is for `firmware/examples/app_nfc_test.rs`.

#![no_std]

use oxiflipper_firmware_apps::app;
use oxiflipper_kit::Family;
use oxiflipper_kit_nfc::families;

#[path = "parts/reads.rs"]
mod reads;

app!(nfc_slix, reads::Reads);

const ID: &str = "nfc_slix";
const FAMILIES: u16 = families(&[Family::Slix]);
