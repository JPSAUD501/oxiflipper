// SPDX-License-Identifier: GPL-3.0-only

#![no_std]
#![no_main]

oxiflipper_firmware_apps::app!(oxiflipper_barcode::Barcode, stack: 14336);
