// SPDX-License-Identifier: GPL-3.0-only

use core::fmt;

use oxiflipper_design::Line;

use crate::formats::{FORMATS, Format, MOST_CUTS};

/// A key as far as it was measured.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Key {
    format: &'static Format,
    /// Only as many as the format has.
    cuts: [u8; MOST_CUTS],
}

/// Why a cut stays as it is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Refusal {
    /// There is no further depth.
    End,
    /// The cut in this place would be too different from it.
    Neighbor(usize),
}

impl Key {
    /// A blank, with each cut at its least.
    pub const fn new(format: &'static Format) -> Self {
        Self { format, cuts: [format.from; MOST_CUTS] }
    }

    pub const fn format(&self) -> &'static Format {
        self.format
    }

    pub fn cuts(&self) -> &[u8] {
        &self.cuts[..usize::from(self.format.cuts)]
    }

    /// Makes this cut one depth deeper, or less deep.
    pub fn cut(&mut self, at: usize, is_deeper: bool) -> Result<(), Refusal> {
        let format = self.format;
        let now = self.cuts()[at];
        let new = if is_deeper { now + 1 } else { now.wrapping_sub(1) };
        if !(format.from..=format.to).contains(&new) {
            return Err(Refusal::End);
        }
        // One from a file may be too different already, and coming closer is right then.
        let is_too_far =
            |other: u8| new.abs_diff(other) > format.neighbors && new.abs_diff(other) > now.abs_diff(other);
        let neighbors = [at.checked_sub(1), Some(at + 1)].into_iter().flatten();
        for neighbor in neighbors {
            if self.cuts().get(neighbor).is_some_and(|other| is_too_far(*other)) {
                return Err(Refusal::Neighbor(neighbor));
            }
        }
        self.cuts[at] = new;
        Ok(())
    }

    /// With the cuts of a file: `2-5-7-5-4`.
    pub fn parse(format: &str, pattern: &str) -> Result<Self, oxiflipper_files::Fault> {
        use oxiflipper_files::Fault;
        let format = FORMATS.iter().find(|one| one.name == format).ok_or(Fault::Unknown)?;
        let mut key = Self::new(format);
        let mut words = pattern.split('-');
        for cut in &mut key.cuts[..usize::from(format.cuts)] {
            let word = words.next().ok_or(Fault::TooFew)?;
            *cut = word.trim().parse().map_err(|_| Fault::NotNumber)?;
            if !(format.from..=format.to).contains(cut) {
                return Err(Fault::OutOfRange);
            }
        }
        words.next().map_or(Ok(key), |_| Err(Fault::TooMany))
    }

    /// As a file has them, and as a locksmith reads them.
    pub fn pattern(&self) -> Line {
        Line::from_format(format_args!("{}", Pattern(self.cuts())))
    }
}

struct Pattern<'a>(&'a [u8]);

impl fmt::Display for Pattern<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.iter().enumerate().try_for_each(|(at, cut)| write!(f, "{}{cut}", if at == 0 { "" } else { "-" }))
    }
}
