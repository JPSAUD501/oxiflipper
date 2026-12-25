// SPDX-License-Identifier: GPL-3.0-only

use core::ops::RangeInclusive;

use crate::{Data, Error, Fault, Field, Line, Part};

const FILETYPE: &str = "Filetype";
const VERSION: &str = "Version";

/// Reads the two lines that say what a file is. Whatever comes before them is ignored.
#[derive(Debug)]
pub struct Header<K: 'static> {
    kinds: &'static [Kind<K>],
    named: Option<&'static Kind<K>>,
}

/// A kind of file that can be opened here.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Kind<K> {
    /// The value of `Filetype`.
    pub name: &'static str,
    pub versions: RangeInclusive<u32>,
    /// What the format calls it.
    pub kind: K,
}

impl<K: Copy> Header<K> {
    pub const fn new(kinds: &'static [Kind<K>]) -> Self {
        Self { kinds, named: None }
    }

    /// What the file is and its version, once both were there. After that, the header is over.
    pub fn read(&mut self, part: &Part<'_>) -> Result<Option<(K, u32)>, Error> {
        match (part.field, self.named) {
            (Some(Field { key: FILETYPE, value }), None) => {
                let name = value.text()?;
                let kind = self.kinds.iter().find(|kind| kind.name == name);
                self.named = Some(kind.ok_or(value.error(Fault::OtherKind))?);
                Ok(None)
            }
            (Some(Field { key: VERSION, value }), Some(named)) => {
                let version = value.numbers().one()?;
                if !named.versions.contains(&version) {
                    return Err(value.error(Fault::OtherVersion(version)));
                }
                Ok(Some((named.kind, version)))
            }
            _ => Ok(None),
        }
    }

    /// What is wrong with a file that ended before its header did.
    pub fn missing(&self) -> Fault {
        Fault::Missing(if self.named.is_none() { FILETYPE } else { VERSION })
    }
}

/// The two lines that every file starts with.
pub const fn header(name: &str, version: u32) -> [Line<'_>; 2] {
    [Line::Field(FILETYPE, Data::Text(name)), Line::Field(VERSION, Data::Number(version))]
}
