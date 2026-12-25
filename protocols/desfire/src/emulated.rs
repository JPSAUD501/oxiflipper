// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_nfc::blocks::{Application, Message, Work};

/// A card that has the number of another one, and nothing else.
///
/// A reader that opens for a number alone takes it for the card. Every other one asks for a key, which nobody has, so
/// it gets no answer at all, as it gets none from Momentum. It is for [`Answering`](oxiflipper_nfc::blocks::Answering).
#[derive(Clone, Default, Debug)]
pub struct NumberOnly {
    heard: Message,
    count: u32,
}

impl NumberOnly {
    /// The last command of the reader, for whoever wants to see what it asks. None is when none came.
    pub fn heard(&self) -> Option<&[u8]> {
        (self.count > 0).then_some(&*self.heard)
    }

    /// How many commands came. A reader that hears nothing asks the same again.
    pub fn count(&self) -> u32 {
        self.count
    }
}

impl Application for NumberOnly {
    fn chosen(&mut self) {}

    fn command(&mut self, command: &[u8], _: &mut Message) -> Work {
        self.heard.clear();
        self.heard.extend(command);
        self.count = self.count.saturating_add(1);
        Work::Silence
    }

    fn resume(&mut self, _: &mut Message) -> Work {
        Work::Silence
    }
}
