// SPDX-License-Identifier: GPL-3.0-only

/// The two serial ports of the header.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Port {
    /// It sends on pin 13 and hears on pin 14.
    Usart,
    /// It sends on pin 15 and hears on pin 16.
    Lpuart,
}

/// What Momentum puts first in this file, and its version.
const MARK: u8 = 0xEA;
const VERSION: u8 = 0;

impl Port {
    /// Where to look for modules, as the `expansion.settings` of Momentum has it. None is a person who turned it off. With a
    /// file that is damaged, or empty because there is none, it is what a new Flipper does.
    pub fn from_momentum(file: &[u8]) -> Option<Self> {
        match *file {
            // After the sum come five bytes that Momentum writes as zeros and never looks at.
            [MARK, VERSION, sum, _, _, _, _, _, choice, ..] if sum == choice => match choice {
                0 => Some(Self::Usart),
                1 => Some(Self::Lpuart),
                _ => None,
            },
            _ => Some(Self::Usart),
        }
    }
}
