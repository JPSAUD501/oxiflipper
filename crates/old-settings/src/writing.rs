// SPDX-License-Identifier: GPL-3.0-only

use core::fmt;

use oxiflipper_files::{Line, Writer, header};

use crate::Old;
use crate::checked::{self, Room};
use crate::options::Options;
use crate::text::{NAME, RADIO_LIMITS};

/// Gives a file in pieces of any size.
#[derive(Debug)]
pub struct Writing<'a>(Shape<'a>);

#[derive(Debug)]
enum Shape<'a> {
    Checked { file: Room, given: usize },
    Text(Writer<Lines<'a>>),
}

/// What comes before the options, and then each of them.
struct Lines<'a> {
    head: &'static [Line<'static>],
    options: &'a dyn Options,
    at: usize,
}

const NAME_HEAD: &[Line<'static>] = &header(NAME.name, 1);
const RADIO_LIMITS_HEAD: &[Line<'static>] = {
    let [kind, version] = header(RADIO_LIMITS, 1);
    &[kind, version, Line::Comment("Whether to allow extended ranges that can break your flipper")]
};

impl<'a> Writing<'a> {
    pub(crate) fn new(old: &'a Old) -> Self {
        let file = match old {
            Old::Keys(value) => checked::write(value),
            Old::Bluetooth(value) => checked::write(value),
            Old::Modules(value) => checked::write(value),
            Old::Notification(value) => checked::write(value),
            Old::Desktop(value) => checked::write(value),
            Old::Power(value) => checked::write(value),
            Old::Infrared(value) => checked::write(value),
            Old::Backlight(value) => checked::write(value),
            Old::Momentum(options) => return Self::text(&[], options),
            Old::Name(options) => return Self::text(NAME_HEAD, options),
            Old::RadioLimits(options) => return Self::text(RADIO_LIMITS_HEAD, options),
        };
        Self(Shape::Checked { file, given: 0 })
    }

    fn text(head: &'static [Line<'static>], options: &'a dyn Options) -> Self {
        Self(Shape::Text(Writer::new(Lines { head, options, at: 0 })))
    }

    /// Writes what comes next at the start of `out`, and says how much. The file is over when it is none.
    pub fn fill(&mut self, out: &mut [u8]) -> usize {
        match &mut self.0 {
            Shape::Checked { file, given } => {
                let rest = &file.file()[*given..];
                let fits = rest.len().min(out.len());
                out[..fits].copy_from_slice(&rest[..fits]);
                *given += fits;
                fits
            }
            Shape::Text(writer) => writer.fill(out),
        }
    }
}

impl<'a> Iterator for Lines<'a> {
    type Item = Line<'a>;

    fn next(&mut self) -> Option<Self::Item> {
        if let Some((line, rest)) = self.head.split_first() {
            self.head = rest;
            return Some(*line);
        }
        let name = self.options.names().get(self.at)?;
        let option = self.options.option(self.at)?;
        self.at += 1;
        Some(Line::Field(name, option.data()))
    }
}

impl fmt::Debug for Lines<'_> {
    fn fmt(&self, to: &mut fmt::Formatter<'_>) -> fmt::Result {
        to.debug_struct("Lines").field("at", &self.at).finish_non_exhaustive()
    }
}
