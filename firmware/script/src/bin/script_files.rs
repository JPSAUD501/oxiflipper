// SPDX-License-Identifier: GPL-3.0-only

#![no_std]
#![no_main]

use oxiflipper_area_scripts::engine::Chore;
use oxiflipper_firmware_script::Brings;

oxiflipper_firmware_script::module!(Brings::chore(Chore::Files));
