// SPDX-License-Identifier: GPL-3.0-only

//! The screens that every card, tag and contact key has, whatever its technology: it is read, it has a name, it is used,
//! copied and changed. So a person learns them once.
//!
//! An area embeds them. It says with [`Tag`] what it has in hand, shows one of these where its own screens would be, and
//! gets back what the person chose. It keeps where the person is, and what is to be done. So each screen here has the
//! name of the area before its own: `rfid.found`, `nfc.found`.

#![no_std]
#![forbid(unsafe_code)]

mod broken;
mod copy;
mod facts;
mod lists;
mod menu;
mod name;
mod read;
mod tag;
mod using;

pub use broken::{Broken, Flaw, Wrong, why};
pub use copy::{Chip, Copied, Copying, Ready, There, it_is};
pub use facts::Facts;
pub use lists::{Door, Doors};
pub use menu::{Chosen, Extra, Menu, Menus};
pub use name::{Free, Naming, Pressed, Wanted, commands, needs_another, show_saved};
pub use read::{Hearing, Reading, Way, show_ways};
pub use tag::{Sort, Tag};
pub use using::{Reader, show_found, show_ready, show_use};

use oxiflipper_ui::Both;

const SAVE: Both = Both("Save", "Salvar");
/// All that can be done with it, in one menu.
const MORE: Both = Both("More", "Mais");
const HOLD_STILL: Both = Both("Hold it still", "Não tire");
const PASSWORD: Both = Both("Password", "Senha");
