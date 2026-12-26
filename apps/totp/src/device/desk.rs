// SPDX-License-Identifier: GPL-3.0-only

use super::{Device, Link, Refusal, Stroke};

/// A computer in the place of the device, for the pictures and the tests.
#[derive(Default)]
pub struct Here {
    link: Option<Link>,
    /// How often it was asked for a computer since then.
    looks: u8,
    typed: [Option<Stroke>; TYPED],
    count: usize,
}

/// A computer takes a moment to see a new keyboard.
const LOOKS: u8 = 10;
/// A code, Enter and Tab.
const TYPED: usize = 16;

impl Here {
    pub fn link(&self) -> Option<Link> {
        self.link
    }

    /// The keys that went down since the last computer was looked for.
    pub fn typed(&self) -> impl Iterator<Item = Stroke> {
        self.typed.iter().take(self.count).flatten().copied()
    }
}

impl Device for Here {
    fn connect(&mut self, link: Link) -> Result<(), Refusal> {
        (self.link, self.looks, self.count) = (Some(link), 0, 0);
        Ok(())
    }

    fn is_connected(&mut self) -> bool {
        self.looks = self.looks.saturating_add(1);
        self.link.is_some() && self.looks > LOOKS
    }

    fn press(&mut self, stroke: Option<Stroke>) -> Result<(), Refusal> {
        if let (Some(_), Some(place)) = (stroke, self.typed.get_mut(self.count)) {
            (*place, self.count) = (stroke, self.count + 1);
        }
        Ok(())
    }

    fn disconnect(&mut self) {
        self.link = None;
    }
}
