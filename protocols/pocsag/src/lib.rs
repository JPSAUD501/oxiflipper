// SPDX-License-Identifier: GPL-3.0-only

//! What pagers are sent: POCSAG at 512, 1200 and 2400 bits in a second. It only listens.
//!
//! - [`Receiver`] is fed what comes out of [`Debounce`](oxiflipper_subghz::Debounce), and gives each page as it ends.
//! - [`Page::text`] reads it with either [`Alphabet`].
//! - [`History`] keeps what was heard.
//! - [`PageFile`] writes the file of a page, and [`PageReader`] reads it.
//!
//! The behavior is that of the app POCSAG Pager, whose source was read for it (see `NOTICE`). The code words, their
//! checksum and the numbering of the frames are those of ITU-R M.584. Where the app loses a page we do not:
//!
//! - One or two wrong bits in a word are corrected, which its checksum is made for. The app takes them as they are.
//! - Many equal bits in a row are counted right at 2400 bits in a second.
//! - Each page comes by itself. Of the pages that follow each other in one transmission, the app has only the address
//!   of the last, with the text of all.
//! - A page that the signal does not finish is given too, and says so.
//!
//! What to listen with comes from `oxiflipper-subghz`. [`FREQUENCY`] and the preset [`PRESET`] are where a new app
//! starts. [`SETTINGS`] is a file for [`SettingsReader`](oxiflipper_subghz::SettingsReader), with the frequencies and
//! presets of the person, and the ones to go through with a [`Hopper`](oxiflipper_subghz::Hopper), which stays where
//! something is louder than [`LOUD`].

#![no_std]
#![forbid(unsafe_code)]

mod file;
mod history;
mod page;
mod receiver;
mod word;

use oxiflipper_subghz::Strength;

pub use file::{PageFile, PageReader, Saved};
pub use history::History;
pub use oxiflipper_subghz::Added;
pub use page::{Alphabet, Call, Function, Heard, Page, Speed, Text};
pub use receiver::Receiver;

/// In hertz: DAPNET, the pager network of radio amateurs.
pub const FREQUENCY: u32 = 439_987_500;
/// The name of the preset in [`Settings::presets`](oxiflipper_subghz::Settings::presets): two frequencies that are
/// 9.5 kHz away from the middle.
pub const PRESET: &str = "FM95";
/// On the card.
pub const SETTINGS: &str = "/ext/pocsag/settings.txt";
pub const LOUD: Strength = Strength(-900);
