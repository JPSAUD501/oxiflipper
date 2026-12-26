// SPDX-License-Identifier: GPL-3.0-only

//! How a record is written: fields of any number of bits, of which many can be missing.

use super::Record;
use crate::bits::bits;

/// A field, or some of them.
pub enum Node<F: 'static> {
    /// One that is told, and how many bits it has. No such field has more than 32.
    Field(F, u8),
    /// One of so many bits that nobody asks for. Zero is one that is known to exist and no more.
    Skip(u8),
    /// First comes a bit for each, with the last bit for the first of them, and then those with a 1.
    Marked(&'static [Self]),
    All(&'static [Self]),
    /// First comes a number of so many bits, and then the same as often as it says.
    Times(u8, &'static Self),
}

impl<F: Copy> Node<F> {
    /// Tells each field that is there.
    ///
    /// Metroflip looks for one field after the other. Whether it is there, it wants to know from a second way through the
    /// record, which does not count what is inside of a field with fields.
    pub fn walk(&self, record: &Record, mut each: impl FnMut(F, u32)) {
        self.go(record, 0, &mut each);
    }

    /// Says where the next one starts.
    fn go(&self, record: &Record, at: usize, each: &mut dyn FnMut(F, u32)) -> usize {
        match self {
            Self::Field(field, count) => {
                each(*field, bits(record, at, usize::from(*count)) as u32);
                at + usize::from(*count)
            }
            Self::Skip(count) => at + usize::from(*count),
            Self::Marked(nodes) => {
                let marks = bits(record, at, nodes.len());
                let marked = nodes.iter().enumerate().filter(|(number, _)| marks >> number & 1 != 0);
                marked.fold(at + nodes.len(), |at, (_, node)| node.go(record, at, each))
            }
            Self::All(nodes) => nodes.iter().fold(at, |at, node| node.go(record, at, each)),
            Self::Times(count, node) => {
                let count = usize::from(*count);
                (0..bits(record, at, count)).fold(at + count, |at, _| node.go(record, at, each))
            }
        }
    }
}
