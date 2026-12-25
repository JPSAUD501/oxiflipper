// SPDX-License-Identifier: GPL-3.0-only

/// The card, as the home screen sees it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Card {
    Missing,
    /// It is there, and cannot be read.
    Broken,
    Fine {
        /// Whether the files that come with the firmware are on it.
        has_our_files: bool,
    },
}

/// Something that the dolphin tells before it does anything else.
///
/// It stays until the person presses Right for a short time. No other key ends it, and no time does: that is Momentum's rule,
/// and whoever has the keys is to follow it. For a [`Letter`](Self::Letter) that key also takes the dolphin up a level.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Notice {
    CardBroken,
    CardFine,
    /// The card does not have the files of the firmware.
    NoFiles,
    /// Where to get them.
    WhereFilesAre,
    /// The dolphin can go up a level.
    Letter,
}

/// What was told already, so that each thing is told once for each card.
#[derive(Clone, Copy, Debug)]
pub struct Notices {
    told_broken: bool,
    told_fine: bool,
    told_no_files: bool,
    has_to_tell_where: bool,
}

impl Notice {
    /// The animation that tells it, in the firmware.
    pub const fn animation(self) -> &'static str {
        match self {
            Self::CardBroken => "L0_SdBad_128x51",
            Self::CardFine => "L0_SdOk_128x51",
            Self::NoFiles => "L0_NoDb_128x51",
            Self::WhereFilesAre => "L0_Url_128x51",
            Self::Letter => "L0_NewMail_128x51",
        }
    }
}

impl Default for Notices {
    fn default() -> Self {
        Self::new()
    }
}

impl Notices {
    /// A card that was in since the start is nothing new.
    pub const fn new() -> Self {
        Self { told_broken: false, told_fine: true, told_no_files: false, has_to_tell_where: false }
    }

    /// What there is to tell now. Ask again when the person is done with one, when the card changes, and when the level can
    /// go up.
    pub fn next(&mut self, card: Card, can_go_up: bool) -> Option<Notice> {
        self.about(card).or(can_go_up.then_some(Notice::Letter))
    }

    fn about(&mut self, card: Card) -> Option<Notice> {
        match card {
            Card::Missing => {
                (self.told_broken, self.told_fine, self.told_no_files) = (false, false, false);
                None
            }
            Card::Broken => {
                let is_told = core::mem::replace(&mut self.told_broken, true);
                (!is_told).then_some(Notice::CardBroken)
            }
            Card::Fine { .. } if !self.told_fine => {
                self.told_fine = true;
                Some(Notice::CardFine)
            }
            Card::Fine { has_our_files: false } if !self.told_no_files => {
                (self.told_no_files, self.has_to_tell_where) = (true, true);
                Some(Notice::NoFiles)
            }
            Card::Fine { .. } if self.told_no_files && self.has_to_tell_where => {
                self.has_to_tell_where = false;
                Some(Notice::WhereFilesAre)
            }
            Card::Fine { .. } => None,
        }
    }
}
