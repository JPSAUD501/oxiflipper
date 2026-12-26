// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_ports::{Connected, ModuleEnd, Modules};

use crate::header::modules;

pub struct Plugged;

impl Modules for Plugged {
    fn connected(&self) -> Option<Connected> {
        modules::connected()
    }

    fn last_end(&self) -> Option<ModuleEnd> {
        modules::last_end()
    }
}
