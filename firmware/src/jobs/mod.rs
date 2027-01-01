// SPDX-License-Identifier: GPL-3.0-only

//! What the works of an area get from the drivers, one file for each area. The task that takes the orders of the shell calls
//! these inside of [`Running::run`](oxiflipper_app::Running::run).

pub mod diagnostics;
pub mod dolphin;
pub mod files;
pub mod infrared;
pub mod login;
pub mod look;
pub mod nfc;
pub mod rfid;
pub mod update;
