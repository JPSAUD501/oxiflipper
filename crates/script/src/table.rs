// SPDX-License-Identifier: GPL-3.0-only

//! The texts that the engine knows by heart, by their number.

use core::cmp::Ordering;

/// The texts are one behind the other. A list of `&str` takes six bytes more for each of them, and in a module each is also
/// an address that has to be moved.
pub(crate) struct Table {
    pub letters: &'static str,
    /// Where each text ends.
    pub ends: &'static [u16],
}

/// A [`Table`] of these texts.
macro_rules! table {
    ($($text:literal)*) => {
        $crate::table::Table { letters: concat!($($text),*), ends: &$crate::table::ends([$($text.len()),*]) }
    };
}
pub(crate) use table;

pub(crate) const fn ends<const COUNT: usize>(lengths: [usize; COUNT]) -> [u16; COUNT] {
    let mut ends = [0; COUNT];
    let (mut index, mut end) = (0, 0);
    while index < COUNT {
        end += lengths[index];
        ends[index] = end as u16;
        index += 1;
    }
    ends
}

impl Table {
    pub fn text(&self, index: usize) -> &'static str {
        let end = |index: usize| self.ends.get(index).map_or(0, |end| *end as usize);
        self.letters.get(end(index.wrapping_sub(1))..end(index)).unwrap_or_default()
    }

    pub fn find(&self, text: &[u8]) -> Option<usize> {
        let letters = self.letters.as_bytes();
        let starts_at = |start: usize| text.first().is_none_or(|first| letters.get(start) == Some(first));
        let mut start = 0;
        for (index, &end) in self.ends.iter().enumerate() {
            let end = end as usize;
            // Nearly all are another one by their length or their first letter.
            if end - start == text.len() && starts_at(start) && letters.get(start..end) == Some(text) {
                return Some(index);
            }
            start = end;
        }
        None
    }

    /// The same for texts that are in the order of their letters.
    pub fn find_sorted(&self, text: &[u8]) -> Option<usize> {
        let (mut low, mut high) = (0, self.ends.len());
        while low < high {
            let middle = (low + high) / 2;
            match self.text(middle).as_bytes().cmp(text) {
                Ordering::Less => low = middle + 1,
                Ordering::Equal => return Some(middle),
                Ordering::Greater => high = middle,
            }
        }
        None
    }
}
