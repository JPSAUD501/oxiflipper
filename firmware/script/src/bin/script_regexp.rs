// SPDX-License-Identifier: GPL-3.0-only

#![no_std]
#![no_main]

use oxiflipper_firmware_script::Brings;
use oxiflipper_script::EXPRESSIONS;

oxiflipper_firmware_script::module!(Brings::Natives(EXPRESSIONS));
