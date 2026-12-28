// SPDX-License-Identifier: GPL-3.0-only

#![no_std]
#![no_main]

use oxiflipper_firmware_script::{Brings, Reader};
use oxiflipper_script::TypeScript;

oxiflipper_firmware_script::module!(Brings::Reader(Reader::of::<TypeScript>()));
