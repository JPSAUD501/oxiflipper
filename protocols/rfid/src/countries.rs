// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_files::{Error, Fault, Field, Kind, Part};

/// The file with the countries of ISO 3166, `lfrfid/assets/iso3166.lfrfid` on the SD card.
pub const COUNTRY_KINDS: &[Kind<()>] = &[Kind { name: "Flipper LFRFID resources", versions: 1..=1, kind: () }];

/// A country, in the words of the file. They come from outside: whoever shows them decides what to do with letters that
/// the display does not have.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Country<'a> {
    pub two_letters: &'a str,
    pub three_letters: &'a str,
    pub name: &'a str,
}

/// Looks for one country in the file.
#[derive(Clone, Copy, Debug)]
pub struct CountryReader {
    code: u16,
}

impl CountryReader {
    /// By the number that an [`FdxB`](crate::FdxB) tag has.
    pub const fn new(code: u16) -> Self {
        Self { code }
    }

    pub fn read<'a>(&self, part: &Part<'a>) -> Result<Option<Country<'a>>, Error> {
        let Some(Field { key, value }) = part.field else { return Ok(None) };
        if key.parse() != Ok(self.code) {
            return Ok(None);
        }
        let mut words = value.text()?.splitn(3, ' ');
        match (words.next(), words.next(), words.next()) {
            (Some(two_letters), Some(three_letters), Some(name)) => {
                Ok(Some(Country { two_letters, three_letters, name: name.trim_ascii() }))
            }
            _ => Err(value.error(Fault::TooFew)),
        }
    }
}
