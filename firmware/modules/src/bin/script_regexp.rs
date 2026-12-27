// SPDX-License-Identifier: GPL-3.0-only

#![no_std]
#![no_main]

use oxiflipper_firmware_modules::entry::Brings;
use oxiflipper_script::EXPRESSIONS;

oxiflipper_firmware_modules::module!(brings Brings::Expressions(EXPRESSIONS));
