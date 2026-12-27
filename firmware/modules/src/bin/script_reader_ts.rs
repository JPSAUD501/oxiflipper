// SPDX-License-Identifier: GPL-3.0-only

#![no_std]
#![no_main]

use oxiflipper_firmware_modules::{entry::Brings, script::Reader};
use oxiflipper_script::TypeScript;

oxiflipper_firmware_modules::module!(brings Brings::Reader(Reader::of::<TypeScript>()));
