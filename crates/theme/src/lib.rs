// SPDX-License-Identifier: GPL-3.0-only

//! The theme that the person chose, on its way to the screens.
//!
//! A theme is a folder on the card with hundreds of files. When the person chooses one, all of it is looked at once, and
//! what we have a place for goes to one [prepared file](PREPARED) in that folder. This takes it from there:
//!
//! - [`Prepared`] reads that file, checks all of it, and writes it to a few pages of the flash, as
//!   [`Theme`](oxiflipper_design::theme::Theme) draws it from where it lies. So it takes no RAM, and is there without a card.
//! - [`Worn`] is what lies there, once every byte of it was checked.
//! - [`Wardrobe`] knows which one the person chose, gives it to the screens, and has it written.
//! - [`move_old`] brings the themes of the first versions of Momentum to where they are now.
//!
//! **Ours are always there.** A part that a theme does not have stays as ours is. One that is damaged, or that lost its
//! power while it was written, does not count at all, and everything is ours.
//!
//! **The flash is only written after a choice of the person:** when they choose, or when a card comes with the theme that
//! they had chosen and that is not there yet.

#![no_std]
#![forbid(unsafe_code)]

mod letters;
mod old;
mod prepared;
mod read;
mod wardrobe;
mod worn;

use core::fmt;

use oxiflipper_design::Text;
use oxiflipper_kept::{NotWritten, Pages, Piece};
use oxiflipper_packs::LONGEST_PACK_NAME;
use oxiflipper_ports::{Files, Folder};
use oxiflipper_stays::Stays;
use oxiflipper_storage::Error;

pub use old::move_old;
pub use prepared::{Block, Header, Kind, PREPARED, Summary};
pub use read::{Prepared, SIDE, has_room};
pub use wardrobe::{Fitting, Shelf, Trial, Wanted, Wardrobe, Workshop};
pub use worn::Worn;

/// The name of the folder of a theme. It is empty for the original.
pub type ThemeName = Text<LONGEST_PACK_NAME>;

/// Where the themes are, each in a folder with its name.
pub const THEMES: Folder = Folder::new("asset_packs");

/// Where they were in the first versions of Momentum.
const OLD_THEMES: Folder = Folder::new("dolphin_custom");

/// The right to write the pages of the theme. An error is for what the chip did not do.
#[allow(async_fn_in_trait, reason = "the device has one core and one executor, so no future is ever sent")]
pub trait Writer {
    type Pages: Pages;

    fn pages(&self) -> &Self::Pages;

    /// Counted from the first page.
    async fn erase(&mut self, page: usize) -> Result<(), NotWritten>;

    /// Counted in pieces from the start of the first page. Each is written only once after its page was erased.
    async fn write(&mut self, piece: usize, bytes: &Piece) -> Result<(), NotWritten>;
}

/// Whether there is anything to [`move_old`], which most cards have nothing of.
pub async fn has_old(files: &mut Files<'_>) -> bool {
    files.stat(OLD_THEMES.itself()).await.is_ok()
}

/// Why the theme from the card is not used.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Unused {
    /// It is not on this card, or was not prepared by this version.
    NotPrepared,
    /// Its prepared file makes no sense.
    Damaged,
    Card(Error),
    /// The flash did not take it.
    NotWritten,
    /// The device has the code for it on the card, and that cannot run.
    NoCode(NoCode),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum NoCode {
    /// There is no memory for it beside what is open.
    NoRoom,
    /// It is not there, or not as this firmware knows it.
    Missing,
}

/// For the log.
impl fmt::Display for Unused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::NotPrepared => "it is not prepared there",
            Self::Damaged => "its prepared file makes no sense",
            Self::Card(why) => return fmt::Debug::fmt(why, f),
            Self::NotWritten => "the flash did not take it",
            Self::NoCode(NoCode::NoRoom) => "there is no room for its code",
            Self::NoCode(NoCode::Missing) => "its code is not on the card",
        })
    }
}

impl From<Error> for Unused {
    fn from(error: Error) -> Self {
        match error {
            Error::NotFound | Error::BadName | Error::IsAFolder | Error::NotAFolder => Self::NotPrepared,
            error => Self::Card(error),
        }
    }
}

impl From<NotWritten> for Unused {
    fn from(_: NotWritten) -> Self {
        Self::NotWritten
    }
}

impl From<oxiflipper_packs::Flaw> for Unused {
    fn from(_: oxiflipper_packs::Flaw) -> Self {
        Self::Damaged
    }
}
