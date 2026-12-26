// SPDX-License-Identifier: GPL-3.0-only

//! What a tag says to the phone that reads it.

use oxiflipper_kit::Language;
use oxiflipper_ndef::{Format, Writer};

/// As many bytes as the largest tag holds.
pub const ROOM: usize = 1872;

pub enum What<'a> {
    Nothing,
    /// As people write it, from left to right.
    Bluetooth([u8; 6]),
    /// A link that starts with `https://` when it says nothing else.
    Web(&'a str),
    /// Any link, as it is.
    Link(&'a str),
    Mail(&'a str),
    Phone(&'a str),
    Text(Language, &'a str),
    Contact {
        first: &'a str,
        last: &'a str,
        mail: &'a str,
        phone: &'a str,
        page: &'a str,
    },
    Wifi {
        network: &'a str,
        key: &'a str,
        security: Security,
        encryption: Encryption,
    },
}

/// The numbers are those of Wi-Fi Simple Configuration.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u16)]
pub enum Security {
    Open = 0x01,
    Wpa2 = 0x20,
    Wpa2Company = 0x10,
    Wpa = 0x02,
    WpaCompany = 0x08,
    /// What some networks with WEP ask for.
    Shared = 0x04,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u16)]
pub enum Encryption {
    Aes = 0x08,
    Wep = 0x02,
    Tkip = 0x04,
    None = 0x01,
}

impl Security {
    pub const ALL: [Self; 6] = [Self::Open, Self::Wpa2, Self::Wpa2Company, Self::Wpa, Self::WpaCompany, Self::Shared];
}

impl Encryption {
    pub const ALL: [Self; 4] = [Self::Aes, Self::Wep, Self::Tkip, Self::None];
}

/// A text that is put together.
struct Whole {
    bytes: [u8; ROOM],
    length: usize,
    is_cut: bool,
}

impl Whole {
    fn new(start: &str) -> Self {
        let mut whole = Self { bytes: [0; ROOM], length: 0, is_cut: false };
        whole.put(start);
        whole
    }

    fn with(mut self, text: &str) -> Self {
        self.put(text);
        self
    }

    fn put(&mut self, text: &str) {
        match self.bytes.get_mut(self.length..self.length + text.len()) {
            Some(room) if !self.is_cut => {
                room.copy_from_slice(text.as_bytes());
                self.length += text.len();
            }
            _ => self.is_cut = true,
        }
    }

    /// In a name of a vCard these three have another meaning, so they get a mark in front.
    fn put_name(&mut self, name: &str) {
        for letter in name.chars() {
            if matches!(letter, '\\' | ';' | ',') {
                self.put("\\");
            }
            self.put(letter.encode_utf8(&mut [0; 4]));
        }
    }

    /// None is one that no tag has room for.
    fn text(&self) -> Option<&str> {
        let text = core::str::from_utf8(&self.bytes[..self.length]).ok()?;
        (!self.is_cut).then_some(text)
    }
}

/// How a value of Wi-Fi Simple Configuration starts.
fn head(kind: u16, length: usize) -> [u8; 4] {
    let ([a, b], [c, d]) = (kind.to_be_bytes(), (length as u16).to_be_bytes());
    [a, b, c, d]
}

impl What<'_> {
    /// Puts the message there and says how long it is. None is that there is no room for it.
    pub fn write(&self, into: &mut [u8]) -> Option<usize> {
        let mut message = Writer::new(into);
        match self {
            Self::Nothing => {}
            Self::Bluetooth(address) => {
                let mut address = *address;
                address.reverse();
                message.record(Format::Media, b"application/vnd.bluetooth.ep.oob", &[&[8, 0], &address]);
            }
            Self::Web(link) => {
                let says_it = ["https://", "http://"].iter().any(|scheme| link.starts_with(scheme));
                message.link(Whole::new(if says_it { "" } else { "https://" }).with(link).text()?);
            }
            Self::Link(link) => message.link(link),
            Self::Mail(mail) => message.link(Whole::new("mailto:").with(mail).text()?),
            Self::Phone(phone) => message.link(Whole::new("tel:").with(phone).text()?),
            Self::Text(language, text) => {
                let language = match language {
                    Language::English => "en",
                    Language::Portuguese => "pt",
                };
                message.text(language, text);
            }
            Self::Contact { first, last, mail, phone, page } => {
                let mut card = Whole::new("BEGIN:VCARD\r\nVERSION:3.0\r\nN:");
                card.put_name(last);
                card.put(";");
                card.put_name(first);
                card.put(";;;\r\nFN:");
                card.put_name(first);
                if !last.is_empty() {
                    card.put(" ");
                    card.put_name(last);
                }
                card.put("\r\n");
                for (name, text) in [("EMAIL:", mail), ("TEL:", phone), ("URL:", page)] {
                    if !text.is_empty() {
                        card.put(name);
                        card.put(text);
                        card.put("\r\n");
                    }
                }
                card.put("END:VCARD\r\n");
                message.contact(card.text()?);
            }
            Self::Wifi { network, key, security, encryption } => {
                let is_open = *security == Security::Open;
                let encryption = if is_open { Encryption::None } else { *encryption };
                // `Writer::wifi` chooses the encryption by itself, and here the person does.
                let (network, key) = (network.as_bytes(), if is_open { &[] } else { key.as_bytes() });
                let payload: [&[u8]; 12] = [
                    &head(0x100E, 35 + network.len() + key.len()),
                    &head(0x1026, 1),
                    &[1],
                    &head(0x1045, network.len()),
                    network,
                    &head(0x1003, 2),
                    &(*security as u16).to_be_bytes(),
                    &head(0x100F, 2),
                    &(encryption as u16).to_be_bytes(),
                    &head(0x1027, key.len()),
                    key,
                    // It is for any device.
                    &[0x10, 0x20, 0, 6, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF],
                ];
                message.record(Format::Media, b"application/vnd.wfa.wsc", &payload);
            }
        }
        message.finish()
    }
}
