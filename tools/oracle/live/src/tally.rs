// SPDX-License-Identifier: GPL-3.0-only

use std::collections::BTreeMap;
use std::fmt;

/// How often each thing came out, with the first example of what is not the same.
pub struct Tally {
    title: &'static str,
    same: BTreeMap<String, usize>,
    explained: BTreeMap<String, (usize, String)>,
    unexplained: BTreeMap<String, (usize, String)>,
}

impl Tally {
    pub fn new(title: &'static str) -> Self {
        Self { title, same: BTreeMap::new(), explained: BTreeMap::new(), unexplained: BTreeMap::new() }
    }

    pub fn same(&mut self, what: impl Into<String>) {
        *self.same.entry(what.into()).or_default() += 1;
    }

    /// The two did not do the same. The reason is a sentence that the README of the oracle or the code has too.
    pub fn differ(&mut self, what: &str, why: Option<&str>, example: impl FnOnce() -> String) {
        let (place, what) = match why {
            Some(why) => (&mut self.explained, format!("{what}: {why}")),
            None => (&mut self.unexplained, what.to_owned()),
        };
        place.entry(what).or_insert_with(|| (0, example())).0 += 1;
    }

    pub fn unexplained(&self) -> usize {
        self.unexplained.values().map(|(count, _)| count).sum()
    }
}

impl fmt::Display for Tally {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(f, "\n{}", self.title)?;
        for (what, count) in &self.same {
            writeln!(f, "{count:>8}  {what}")?;
        }
        for (mark, differences) in [("differs", &self.explained), ("NO REASON", &self.unexplained)] {
            for (what, (count, example)) in differences {
                writeln!(f, "{count:>8}  {mark}, {what}\n            {example}")?;
            }
        }
        Ok(())
    }
}
