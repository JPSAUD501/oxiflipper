// SPDX-License-Identifier: GPL-3.0-only

//! Installs a package from the card: one of ours, or one of another firmware for the Flipper, as it was downloaded.
//!
//! [`run`] does all of it, and can be cut at any point and run again. In order:
//!
//! 1. [`check`] and [`check_files`] read the whole package and say why it cannot be installed. Nothing has changed by
//!    then. Only the second one unpacks something, so the first needs little memory.
//! 2. [`save_settings`] keeps the settings beside the package, as Momentum does. Those of ours are among them, because the
//!    device left them on the card with [`write_own`].
//! 3. [`Install`] says which page of the flash comes next, and [`write`] does it.
//! 4. [`put_files`] puts the files of the package on the card.
//!
//! The radio stack and the option bytes are compared and never written: there is no code for that here, and no
//! [`Page`](oxiflipper_rescue::Page) to do it with.

#![no_std]
#![forbid(unsafe_code)]

mod archive;
mod card;
mod check;
mod dfu;
mod extract;
mod files;
mod install;
mod list;
mod own;
mod problem;
mod progress;
mod run;
mod settings;
mod there;
mod trash;
mod work;

pub use oxiflipper_archive::{Damaged, Event, Unpacker, header};
pub use oxiflipper_hash::Md5;

pub use archive::{Sink, read_archive};
pub use card::Files;
pub use check::{Checked, Device, check, check_files};
pub use dfu::Image;
pub use extract::{Extraction, Found};
pub use files::{Repaired, STAGING, put_files, repair_files};
pub use install::{Act, Install, Way, write};
pub use list::{LIST, Line, Lines};
pub use own::{OWN, OwnCheck, Show, write_own};
pub use problem::{Part, Problem, Reason, Step};
pub use progress::{COMPARE_PAGE, PUT_KILOBYTE, SAVE, WRITE_PAGE};
pub use run::{End, LAST, PICTURES, UNTOLD, has_firmware, run};
pub use settings::{BACKUP, Restored, SETTINGS, check_settings, restore_settings, save_settings};
pub use there::has_files;
pub use trash::Trash;
pub use work::{Desk, Workspace};
