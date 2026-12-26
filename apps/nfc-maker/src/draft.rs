// SPDX-License-Identifier: GPL-3.0-only

//! The tag that is being made, and the rows of its form.

use oxiflipper_design::Line;
use oxiflipper_kit::Language;

use crate::{
    message::{Encryption, ROOM, Security, What},
    tag::{Numbers, Tag},
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Web,
    Text,
    Contact,
    Wifi,
    Phone,
    Mail,
    Bluetooth,
    Link,
    Empty,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Field {
    First,
    Last,
    Mail,
    Phone,
    Page,
    Web,
    Text,
    Link,
    Network,
    Key,
}

/// A row of the form.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Entry {
    Address,
    Text(Field),
    Security,
    Encryption,
    Tag,
    Uid,
    Save,
}

/// The texts of a contact, which has the most.
const TEXTS: usize = 5;

pub struct Draft {
    pub kind: Kind,
    /// As [`Kind::fields`] has them.
    texts: [Line; TEXTS],
    pub address: Option<[u8; 6]>,
    pub security: Security,
    pub encryption: Encryption,
    /// None is the smallest that fits.
    pub tag: Option<Tag>,
    pub numbers: Numbers,
    /// What the person called it.
    pub name: Line,
    pub has_changed: bool,
    /// Of the message. None is that no tag has room for it.
    pub length: Option<usize>,
}

impl Kind {
    pub const ALL: [Self; 9] = [
        Self::Web,
        Self::Text,
        Self::Contact,
        Self::Wifi,
        Self::Phone,
        Self::Mail,
        Self::Bluetooth,
        Self::Link,
        Self::Empty,
    ];

    const fn fields(self) -> &'static [Field] {
        match self {
            Self::Web => &[Field::Web],
            Self::Text => &[Field::Text],
            Self::Contact => &[Field::First, Field::Last, Field::Mail, Field::Phone, Field::Page],
            Self::Wifi => &[Field::Network, Field::Key],
            Self::Phone => &[Field::Phone],
            Self::Mail => &[Field::Mail],
            Self::Link => &[Field::Link],
            Self::Bluetooth | Self::Empty => &[],
        }
    }
}

impl Field {
    /// In letters. The first five are as long as in Momentum. A network has 32 at most, and a password 64.
    pub const fn longest(self) -> usize {
        match self {
            Self::First | Self::Last => 89,
            Self::Mail => 127,
            Self::Phone => 16,
            Self::Page | Self::Web | Self::Text | Self::Link => 247,
            Self::Network => 32,
            Self::Key => 64,
        }
    }

    /// Whether each space in it is a part of it.
    pub const fn is_exact(self) -> bool {
        matches!(self, Self::Text | Self::Network | Self::Key)
    }
}

impl Draft {
    pub fn new(kind: Kind, numbers: Numbers) -> Self {
        Self {
            kind,
            texts: core::array::from_fn(|_| Line::default()),
            address: None,
            security: Security::Wpa2,
            encryption: Encryption::Aes,
            tag: None,
            numbers,
            name: Line::default(),
            has_changed: false,
            length: Some(0),
        }
    }

    /// Nothing when there is no such field.
    pub fn text(&self, field: Field) -> &str {
        let mut fields = self.kind.fields().iter().zip(&self.texts);
        fields.find_map(|(other, text)| (*other == field).then_some(text.as_str())).unwrap_or("")
    }

    pub fn set(&mut self, field: Field, new: &str) {
        let mut fields = self.kind.fields().iter().zip(&mut self.texts);
        if let Some((_, text)) = fields.find(|(other, _)| **other == field) {
            *text = Line::from_format(format_args!("{new}"));
        }
    }

    /// Whether the message makes no sense without it.
    pub fn is_needed(&self, field: Field) -> bool {
        self.kind != Kind::Contact || field == Field::First
    }

    fn all_entries(&self) -> impl Iterator<Item = Entry> {
        let is_open = self.kind == Kind::Wifi && self.security == Security::Open;
        let texts = self.kind.fields().iter().filter(move |field| !(is_open && **field == Field::Key));
        let texts = texts.map(|field| Entry::Text(*field));
        let address = (self.kind == Kind::Bluetooth).then_some(Entry::Address);
        let security = (self.kind == Kind::Wifi).then_some(Entry::Security);
        let encryption = (self.kind == Kind::Wifi && !is_open).then_some(Entry::Encryption);
        let ours = address.into_iter().chain(texts).chain(security).chain(encryption);
        ours.chain([Entry::Tag, Entry::Uid, Entry::Save])
    }

    pub fn entry(&self, at: usize) -> Option<Entry> {
        self.all_entries().nth(at)
    }

    pub fn count(&self) -> usize {
        self.all_entries().count()
    }

    pub fn row_of(&self, entry: Entry) -> usize {
        self.all_entries().position(|other| other == entry).unwrap_or(0)
    }

    /// The first row that still has to be filled in.
    pub fn missing(&self) -> Option<Entry> {
        self.all_entries().find(|entry| match entry {
            Entry::Address => self.address.is_none(),
            Entry::Text(field) => self.is_needed(*field) && self.text(*field).is_empty(),
            _ => false,
        })
    }

    pub fn is_given(&self, entry: Entry) -> bool {
        match entry {
            Entry::Address => self.address.is_some(),
            Entry::Text(field) => !self.text(field).is_empty(),
            Entry::Security | Entry::Encryption | Entry::Tag | Entry::Uid | Entry::Save => true,
        }
    }

    fn what(&self, language: Language) -> What<'_> {
        match self.kind {
            Kind::Web => What::Web(self.text(Field::Web)),
            Kind::Text => What::Text(language, self.text(Field::Text)),
            Kind::Contact => What::Contact {
                first: self.text(Field::First),
                last: self.text(Field::Last),
                mail: self.text(Field::Mail),
                phone: self.text(Field::Phone),
                page: self.text(Field::Page),
            },
            Kind::Wifi => What::Wifi {
                network: self.text(Field::Network),
                key: self.text(Field::Key),
                security: self.security,
                encryption: self.encryption,
            },
            Kind::Phone => What::Phone(self.text(Field::Phone)),
            Kind::Mail => What::Mail(self.text(Field::Mail)),
            Kind::Bluetooth => What::Bluetooth(self.address.unwrap_or_default()),
            Kind::Link => What::Link(self.text(Field::Link)),
            Kind::Empty => What::Nothing,
        }
    }

    pub fn write(&self, language: Language, into: &mut [u8; ROOM]) -> Option<usize> {
        self.what(language).write(into)
    }

    /// After anything that the message says is another.
    pub fn measure(&mut self, language: Language) {
        self.length = self.write(language, &mut [0; ROOM]);
    }

    /// The one that the person chose, or the smallest with room.
    pub fn chosen_tag(&self) -> Option<Tag> {
        self.tag.or_else(|| Tag::smallest(self.length?))
    }

    pub fn choose(&mut self, tag: Option<Tag>) {
        self.tag = tag;
        if let Some(tag) = tag {
            self.numbers.fit(tag);
        }
        self.has_changed = true;
    }

    /// A name that says what is on it.
    pub fn own_name(&self, kind: &str) -> Line {
        const LETTERS: usize = 24;
        let short = |text: &str| {
            let end = text.char_indices().nth(LETTERS).map_or(text.len(), |(end, _)| end);
            Line::from_format(format_args!("{}", text[..end].trim_end()))
        };
        let site = |field| {
            let link = self.text(field);
            let link = link.split_once("://").map_or(link, |(_, rest)| rest);
            short(link.split(['/', '?', '#']).next().unwrap_or(link))
        };
        let name = match self.kind {
            Kind::Web => site(Field::Web),
            Kind::Link => site(Field::Link),
            Kind::Text => short(self.text(Field::Text)),
            Kind::Contact => {
                let (first, last) = (self.text(Field::First), self.text(Field::Last));
                short(Line::from_format(format_args!("{first} {last}")).as_str())
            }
            Kind::Wifi => short(self.text(Field::Network)),
            Kind::Phone => short(self.text(Field::Phone)),
            Kind::Mail => short(self.text(Field::Mail)),
            Kind::Bluetooth | Kind::Empty => Line::default(),
        };
        if name.as_str().is_empty() { short(kind) } else { name }
    }
}
