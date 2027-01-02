// SPDX-License-Identifier: GPL-3.0-only

#![cfg(any(not(feature = "code"), feature = "commands"))]

use oxiflipper_area_nfc::{self as nfc, parts::typed::Typed};
use oxiflipper_operations::CardWork;

use crate::{
    antenna::LentAntenna,
    commands::{self, File},
};

/// What a part with the code of a work for the commands with a card and its file gets.
pub struct CardJob<'d> {
    pub one: CardWork<'d>,
    pub ports: nfc::Ports<'d, LentAntenna<'d>>,
}

/// The part with the code of these.
pub const fn file_of(typed: Typed) -> File {
    use commands::Serves;
    match typed {
        Typed::Scans => commands::CardScans::FILE,
        Typed::ScansBlocks => commands::ScansBlocks::FILE,
        Typed::ReadsTags => commands::ReadsTags::FILE,
        Typed::ReadsBlocks => commands::ReadsBlocks::FILE,
        Typed::ReadsOthers => commands::ReadsOthers::FILE,
        Typed::UnlocksTags => commands::UnlocksTags::FILE,
        Typed::UnlocksSlix => commands::UnlocksSlix::FILE,
        Typed::UnlocksFelica => commands::UnlocksFelica::FILE,
        Typed::SavesTags => commands::SavesTags::FILE,
        Typed::SavesOthers => commands::SavesOthers::FILE,
        Typed::Opens => commands::OpensCards::FILE,
        Typed::ActsAsTag => commands::ActsAsTag::FILE,
        Typed::ActsAsType4 => commands::ActsAsType4::FILE,
        Typed::ActsAsV => commands::ActsAsV::FILE,
        Typed::ActsAsFelica => commands::ActsAsFelica::FILE,
        Typed::ActsAsNumber => commands::ActsAsNumber::FILE,
    }
}
