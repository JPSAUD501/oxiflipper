// SPDX-License-Identifier: GPL-3.0-only

#![cfg(any(not(feature = "code"), feature = "commands"))]

use oxiflipper_area_nfc::{self as nfc, parts::typed::Typed};
use oxiflipper_operations::{CardWork, CardWorks as Works};
use oxiflipper_ui::Ending;

use crate::{
    Begun,
    antenna::{Antenna, LentAntenna},
    commands,
};

/// Does what the commands with a card and its file ask. The firmware brings the part with the code of each work, in memory
/// of its own, and the part of those commands only waits for its end.
pub trait CardWorks {
    fn perform<'w>(&'w mut self, antenna: &'w mut dyn Antenna, one: CardWork<'w>) -> Begun<'w>;
}

/// What the part of the commands has of it.
pub struct LentWorks<'p> {
    pub works: &'p mut dyn CardWorks,
    pub antenna: &'p mut dyn Antenna,
}

impl Works for LentWorks<'_> {
    async fn perform(&mut self, one: CardWork<'_>) -> Ending {
        self.works.perform(&mut *self.antenna, one).await
    }
}

/// What a part with the code of such works gets.
pub struct CardJob<'d> {
    pub one: CardWork<'d>,
    pub ports: nfc::Ports<'d, LentAntenna<'d>>,
}

/// The part with the code of these.
pub const fn file_of(typed: Typed) -> &'static str {
    use commands::Serves;
    match typed {
        Typed::Scans => commands::CardScans::FILE,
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
        Typed::ActsAsOther => commands::ActsAsOther::FILE,
        Typed::ActsAsNumber => commands::ActsAsNumber::FILE,
    }
}
