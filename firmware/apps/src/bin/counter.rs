// SPDX-License-Identifier: GPL-3.0-only

#![no_std]
#![no_main]

oxiflipper_firmware_apps::app!(oxiflipper_counter::Counter, stack: 4096);
