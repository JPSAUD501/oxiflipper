// SPDX-License-Identifier: GPL-3.0-only

//! What programs get when they ask, on a card in memory.

#[path = "../../../storage/tests/files/card.rs"]
#[allow(dead_code, reason = "the tests of the files use the rest")]
mod card;
mod commands;
mod fake;
mod messages;
mod momentum;
mod script;

use card::Image;

/// As a computer wrote them, with files of their own.
const FAT32: &[u8] = include_bytes!("../../../storage/tests/files/cards/fat32.card");
const EXFAT: &[u8] = include_bytes!("../../../storage/tests/files/cards/exfat.card");

fn cards() -> [Image; 2] {
    [FAT32, EXFAT].map(Image::load)
}
