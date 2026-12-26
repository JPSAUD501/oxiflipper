// SPDX-License-Identifier: GPL-3.0-only

use core::fmt;

use oxiflipper_design::{Action, Content, Details, Fact, Name, Scroll, Text, View};
use oxiflipper_ui::{Both, Language, Shown};

use crate::SAVE;

const EDIT: Both = Both("Edit", "Editar");
const FOLDER: Both = Both("Folder", "Pasta");

/// What is known of a tag, in the order that it is shown.
#[derive(Clone)]
pub struct Facts {
    rows: [(Both, Text<48>); Self::MOST],
    count: usize,
}

impl Default for Facts {
    fn default() -> Self {
        Self { rows: core::array::from_fn(|_| (Both("", ""), Text::default())), count: 0 }
    }
}

impl Facts {
    /// Of a tag. The folder comes after them. The chip of an animal says the most.
    pub const MOST: usize = 15;

    pub fn push(&mut self, name: Both, value: fmt::Arguments<'_>) {
        if let Some(place) = self.rows.get_mut(self.count) {
            *place = (name, Text::from_format(value));
            self.count += 1;
        }
    }

    pub fn iter(&self) -> impl Iterator<Item = (Both, &str)> {
        self.rows[..self.count].iter().map(|(name, value)| (*name, value.as_str()))
    }

    /// `folder` is of one that is saved.
    pub fn show(&self, title: &str, folder: Option<&str>, scroll: &Scroll, to: &mut Shown<'_>, language: Language) {
        let mut facts = [const { Fact::new("", "") }; Self::MOST + 1];
        let of_file = folder.map(|folder| (FOLDER, folder));
        let mut count = 0;
        for (place, (name, value)) in facts.iter_mut().zip(self.iter().chain(of_file)) {
            *place = Fact::new(name.of(language), value);
            count += 1;
        }
        let action = Action::press(if folder.is_some() { EDIT } else { SAVE }.of(language));
        let content = Content::Details(Details { facts: &facts[..count], scroll });
        to.view("details", &View { action: Some(action), ..View::new(Name(title), content) });
    }
}
