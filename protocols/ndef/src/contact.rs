// SPDX-License-Identifier: GPL-3.0-only

use core::iter;

use crate::{Payload, Text};

/// A contact as a vCard, which is lines of text.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Contact<'m>(pub(crate) Payload<'m>);

/// What a line of a contact is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Field {
    Name,
    /// The same name in parts, with a `;` between them and the family's first.
    NameParts,
    Phone,
    Email,
    Organization,
    Title,
    Link,
    Address,
    Birthday,
    Note,
}

const FIELDS: [(&str, Field); 10] = [
    ("FN", Field::Name),
    ("N", Field::NameParts),
    ("TEL", Field::Phone),
    ("EMAIL", Field::Email),
    ("ORG", Field::Organization),
    ("TITLE", Field::Title),
    ("URL", Field::Link),
    ("ADR", Field::Address),
    ("BDAY", Field::Birthday),
    ("NOTE", Field::Note),
];

impl<'m> Contact<'m> {
    /// All of it, as it is written there.
    pub fn text(&self) -> Text<'m> {
        Text::utf_8(self.0)
    }

    /// The lines that say something for a person, in order.
    pub fn fields(&self) -> impl Iterator<Item = (Field, Text<'m>)> + use<'m> {
        let mut rest = self.0;
        iter::from_fn(move || {
            loop {
                let line = rest;
                rest.find(|byte| *byte == b'\n');
                if let Some(found) = field(line) {
                    return Some(found);
                }
                if rest.is_empty() {
                    return None;
                }
            }
        })
    }
}

/// The name of a line can have a group in front, and goes on after a `;` with how it is meant.
fn field(line: Payload<'_>) -> Option<(Field, Text<'_>)> {
    let mut value = line;
    let mut name = [0; 8];
    let mut length = 0;
    let mut is_named = false;
    loop {
        match value.next()? {
            b':' => break,
            b'\n' => return None,
            b';' => is_named = true,
            b'.' if !is_named => length = 0,
            byte if !is_named => {
                *name.get_mut(length)? = byte.to_ascii_uppercase();
                length += 1;
            }
            _ => {}
        }
    }
    let (_, field) = FIELDS.into_iter().find(|(wanted, _)| wanted.as_bytes() == &name[..length])?;
    Some((field, Text::line(value)))
}
