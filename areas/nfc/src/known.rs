// SPDX-License-Identifier: GPL-3.0-only

//! What the memory of a card says to a person: the link of a tag, or the dates of a bank card. This is the one place for
//! such facts. Whoever learns to read another card adds it to [`Known::of`], and every screen has it then.

use core::fmt;

use oxiflipper_design::Text;
use oxiflipper_felica::{Kind, LiteBlock};
use oxiflipper_ndef::{Area, Field, LinkKind, Meaning, Record};
use oxiflipper_type4::Tag;
use oxiflipper_ui::Both;

use crate::held::Dump;

const LINK: Both = Both("Link", "Link");
const TEXT: Both = Both("Text", "Texto");
const CONTACT: Both = Both("Contact", "Contato");
const PHONE: Both = Both("Phone", "Telefone");
const MESSAGE: Both = Both("Message", "Mensagem");
const MAIL: Both = Both("Mail", "E-mail");
const PLACE: Both = Both("Place", "Lugar");
const WIFI: Both = Both("Wi-Fi", "Wi-Fi");
const BLUETOOTH: Both = Both("Bluetooth", "Bluetooth");
const APP: Both = Both("App", "App");
const OTHER: Both = Both("Other", "Outro");
const NUMBER: Both = Both("Number", "Número");
const NAME: Both = Both("Name", "Nome");
const EXPIRES: Both = Both("Expires", "Validade");

/// The facts of a card, the most wanted first.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Known {
    /// What a person looks for: "Clipper $12.50". Empty for a card that is only its kind and its number. A private number
    /// is never here.
    pub title: Text<32>,
    rows: [(Both, Text<48>); Self::MOST],
    count: usize,
}

impl Default for Known {
    fn default() -> Self {
        let rows = core::array::from_fn(|_| (Both("", ""), Text::default()));
        Self { title: Text::default(), rows, count: 0 }
    }
}

impl Known {
    pub const MOST: usize = 6;

    pub(crate) fn of(dump: &mut Dump) -> Self {
        let mut known = Self::default();
        match dump {
            Dump::Ultralight(card) => {
                let pages = |at: usize| card.page((at / 4) as u16).map(|page| page[at % 4]);
                known.add_records(Area::type_2(&pages));
            }
            Dump::Type4 { rest, memory } => {
                let tag = Tag::with(memory, rest.clone());
                let message = tag.message();
                let bytes = |at: usize| message.get(at).copied();
                known.add_records(Some(Area::type_4(&bytes, message.len())));
            }
            Dump::V { card, .. } => {
                let size = usize::from(card.size()).max(1);
                let blocks = |at: usize| {
                    let block = card.block((at / size) as u16).filter(|block| block.is_read)?;
                    block.data.get(at % size).copied()
                };
                known.add_records(Area::type_5(&blocks));
            }
            Dump::Felica(card) if card.kind() == Kind::Lite => {
                let blocks = |at: usize| {
                    let block = LiteBlock::at(at / 16).filter(|block| matches!(block, LiteBlock::Pad(_)))?;
                    card.block(block)?.data.get(at % 16).copied()
                };
                known.add_records(Area::type_3(&blocks));
            }
            Dump::Bank { data, .. } => {
                if let Some(number) = data.number() {
                    let mut text = Text::<48>::default();
                    for (at, digit) in number.digits().enumerate() {
                        if at > 0 && at % 4 == 0 {
                            text.push(' ');
                        }
                        text.push(char::from(b'0' + digit % 10));
                    }
                    known.push(NUMBER, format_args!("{}", text.as_str()));
                }
                if let Some(date) = data.expires() {
                    known.push(EXPIRES, format_args!("{:02}/{:02}", date.month, date.year));
                }
                if !data.holder().is_empty() {
                    known.push(NAME, format_args!("{}", data.holder().as_str()));
                }
                if !data.name().is_empty() {
                    known.push(APP, format_args!("{}", data.name().as_str()));
                }
            }
            _ => {}
        }
        known
    }

    pub fn push(&mut self, name: Both, value: fmt::Arguments<'_>) {
        if let Some(place) = self.rows.get_mut(self.count) {
            *place = (name, Text::from_format(value));
            self.count += 1;
        }
    }

    pub fn rows(&self) -> impl Iterator<Item = (Both, &str)> {
        self.rows[..self.count].iter().map(|(name, value)| (*name, value.as_str()))
    }

    fn push_text(&mut self, name: Both, text: oxiflipper_ndef::Text<'_>) {
        let mut value = Text::<48>::default();
        text.letters().all(|letter| value.push(letter));
        self.push(name, format_args!("{}", value.as_str()));
    }

    fn add_records(&mut self, area: Option<Area<'_>>) {
        for record in area.iter().flat_map(Area::messages).flat_map(|message| message.records()) {
            match record.meaning() {
                Meaning::Poster => record.inside().for_each(|record| self.add_record(&record)),
                _ => self.add_record(&record),
            }
        }
    }

    fn add_record(&mut self, record: &Record<'_>) {
        match record.meaning() {
            Meaning::Nothing | Meaning::Poster => {}
            Meaning::Link(link) => {
                let name = match link.link_kind() {
                    LinkKind::Web | LinkKind::Other => LINK,
                    LinkKind::Call => PHONE,
                    LinkKind::Mail => MAIL,
                    LinkKind::ShortMessage => MESSAGE,
                    LinkKind::Place => PLACE,
                };
                self.push_text(name, link);
            }
            Meaning::Text { text, .. } => self.push_text(TEXT, text),
            Meaning::Contact(contact) => {
                for (field, text) in contact.fields() {
                    match field {
                        Field::Name => self.push_text(CONTACT, text),
                        Field::Phone => self.push_text(PHONE, text),
                        Field::Email => self.push_text(MAIL, text),
                        _ => {}
                    }
                }
            }
            Meaning::Wifi(wifi) => self.push_text(WIFI, wifi.name),
            Meaning::Bluetooth(device) => match device.name {
                Some(name) => self.push_text(BLUETOOTH, name),
                None => self.push(BLUETOOTH, format_args!("{}", crate::card::Hex(&device.address))),
            },
            Meaning::AndroidApp(name) => self.push_text(APP, name),
            Meaning::Media(name) | Meaning::External(name) => self.push_text(OTHER, name),
            Meaning::Unknown | Meaning::Broken => self.push(OTHER, format_args!("{} bytes", record.payload.length())),
        }
    }
}
