// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_files::{Error, Fault, Value};

use crate::Size;

/// What becomes of the pictures of an animation on a dark display, where all else is turned over. It is a line of ours:
/// in a `meta.txt` it is for one animation, and in a `manifest.txt`, before the first name, for all of them. Another
/// firmware reads past it.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Dark {
    /// They are turned over too, when there is no such line.
    #[default]
    Turns,
    /// `Dark: keep`: they stay as they are.
    Keeps,
    /// `Dark: night`: those that are mostly dark stay, and those of the day before it are turned over.
    KeepsNights,
}

impl Dark {
    pub(crate) const KEY: &str = "Dark";

    pub(crate) fn read(value: Value<'_>) -> Result<Self, Error> {
        match value.text()? {
            "keep" => Ok(Self::Keeps),
            "night" => Ok(Self::KeepsNights),
            _ => Err(value.error(Fault::Unknown)),
        }
    }

    /// Whether this picture of it stays, with a bit for each dot.
    pub fn stays(self, size: Size, dots: &[u8]) -> bool {
        let is_night = || 2 * dots.iter().map(|byte| byte.count_ones()).sum::<u32>() > size.dots();
        self == Self::Keeps || self == Self::KeepsNights && is_night()
    }
}
