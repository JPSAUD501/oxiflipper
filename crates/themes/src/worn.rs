// SPDX-License-Identifier: GPL-3.0-only

//! What a device keeps of a theme once the person chose it: the pages of its flash, which are in memory here.

use oxiflipper_design::theme::Theme;
use oxiflipper_kept::{PAGE, Pages};
use oxiflipper_pretend::ThemePages;

pub struct Worn {
    pages: ThemePages,
    /// All of them, for whoever draws with it.
    bytes: Vec<u8>,
}

impl Worn {
    /// None when a page cannot be read.
    pub fn of(pages: &ThemePages) -> Option<Self> {
        let mut bytes = vec![0; ThemePages::COUNT * PAGE];
        pages.read(0, &mut bytes).ok()?;
        Some(Self { pages: pages.clone(), bytes })
    }

    /// As the screens are drawn with it.
    pub fn theme(&self) -> Option<Theme<'_>> {
        oxiflipper_theme::Worn::find(&self.pages).map(|worn| worn.theme(&self.bytes))
    }
}
