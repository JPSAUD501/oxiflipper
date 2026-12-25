// SPDX-License-Identifier: GPL-3.0-only

use core::ops::RangeInclusive;

use crate::{Data, Error, Fault, Field, Line, Part};

const FILETYPE: &str = "Filetype";
const VERSION: &str = "Version";

/// Reads the two lines that say what a file is. Whatever comes before them is ignored.
#[derive(Debug)]
pub struct Header<K: 'static> {
    kinds: &'static [Kind<K>],
    needs: Needs<K>,
}

#[derive(Debug)]
enum Needs<K: 'static> {
    Kind,
    Version(&'static Kind<K>),
    Nothing,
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
        Self { kinds, needs: Needs::Kind }
    }

    /// What the file is and its version, with the line that ends the header. A later line is none of it.
    pub fn read(&mut self, part: &Part<'_>) -> Result<Option<(K, u32)>, Error> {
        match (part.field, &self.needs) {
            (Some(Field { key: FILETYPE, value }), Needs::Kind) => {
                let name = value.text()?;
                let kind = self.kinds.iter().find(|kind| kind.name == name);
                self.needs = Needs::Version(kind.ok_or(value.error(Fault::OtherKind))?);
                Ok(None)
            }
            (Some(Field { key: VERSION, value }), Needs::Version(named)) => {
                let (version, kind) = (value.numbers().one()?, named.kind);
                if !named.versions.contains(&version) {
                    return Err(value.error(Fault::OtherVersion(version)));
                }
                self.needs = Needs::Nothing;
                Ok(Some((kind, version)))
            }
            _ => Ok(None),
        }
    }

    /// What is wrong with a file that ended here, if its header did not.
    pub const fn missing(&self) -> Option<Fault> {
        match self.needs {
            Needs::Kind => Some(Fault::Missing(FILETYPE)),
            Needs::Version(_) => Some(Fault::Missing(VERSION)),
            Needs::Nothing => None,
        }
    }
}

/// The two lines that every file starts with.
pub const fn header(name: &str, version: u32) -> [Line<'_>; 2] {
    [Line::Field(FILETYPE, Data::Text(name)), Line::Field(VERSION, Data::Number(version))]
}
