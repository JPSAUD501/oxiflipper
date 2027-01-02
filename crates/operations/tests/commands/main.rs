// SPDX-License-Identifier: GPL-3.0-only

//! The words that Momentum's own command line got, and what it answered, over the jobs of the areas. What is heard and
//! what goes out is real: the pulses are those of a remote and of a tag, and a card answers as it does in the air.

mod bench;
mod bluetooth;
mod buzzer;
#[path = "../../../storage/tests/files/card.rs"]
#[allow(dead_code, unused_imports, reason = "the tests of the files use the rest")]
mod card;
mod contacts;
mod dialogs;
#[path = "../../../device/tests/asked/fake.rs"]
#[allow(dead_code, reason = "the tests of the commands themselves use the rest")]
mod fake;
mod infrared;
mod nfc;
mod own;
mod pins;
mod rfid;
mod subghz;
mod turns;
mod updates;
