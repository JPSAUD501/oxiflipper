// SPDX-License-Identifier: GPL-3.0-only

use core::fmt::{self, Write};

use oxiflipper_design::Fact;
use oxiflipper_kit::Language;

/// More than the longest section has.
const MOST: usize = 32;
const ROOM: usize = 1024;

/// The facts of one section, with all their values in one text. What has no more room is left out.
pub struct Sheet {
    text: [u8; ROOM],
    length: usize,
    /// The name of each, and where its value ends.
    facts: [(&'static str, usize); MOST],
    count: usize,
}

impl Sheet {
    pub const fn new() -> Self {
        Self { text: [0; ROOM], length: 0, facts: [("", 0); MOST], count: 0 }
    }

    pub fn add(&mut self, name: &'static str, value: fmt::Arguments<'_>) {
        let before = self.length;
        if self.count < MOST && self.write_fmt(value).is_ok() {
            self.facts[self.count] = (name, self.length);
            self.count += 1;
        } else {
            self.length = before;
        }
    }

    /// One that has numbers with parts, written with a dot, as the language has them.
    pub fn number(&mut self, language: Language, name: &'static str, value: fmt::Arguments<'_>) {
        self.add(name, format_args!("{}", language.number(value).as_str()));
    }

    pub fn show(&self, show: impl FnOnce(&[Fact<'_>])) {
        let mut facts = [Fact::new("", ""); MOST];
        let mut from = 0;
        for (fact, (name, to)) in facts.iter_mut().zip(&self.facts[..self.count]) {
            *fact = Fact::new(name, str::from_utf8(&self.text[from..*to]).unwrap_or_default());
            from = *to;
        }
        show(&facts[..self.count]);
    }
}

impl Write for Sheet {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        let end = self.length + text.len();
        self.text.get_mut(self.length..end).ok_or(fmt::Error)?.copy_from_slice(text.as_bytes());
        self.length = end;
        Ok(())
    }
}
