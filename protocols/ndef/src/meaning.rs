// SPDX-License-Identifier: GPL-3.0-only

use crate::{Contact, Format, Payload, Record, Text};

/// The start of a link, by the number that it has. From the NFC Forum's URI Record Type Definition.
pub(crate) const PREFIXES: [&str; 36] = [
    "",
    "http://www.",
    "https://www.",
    "http://",
    "https://",
    "tel:",
    "mailto:",
    "ftp://anonymous:anonymous@",
    "ftp://ftp.",
    "ftps://",
    "sftp://",
    "smb://",
    "nfs://",
    "ftp://",
    "dav://",
    "news:",
    "telnet://",
    "imap:",
    "rtsp://",
    "urn:",
    "pop:",
    "sip:",
    "sips:",
    "tftp:",
    "btspp://",
    "btl2cap://",
    "btgoep://",
    "tcpobex://",
    "irdaobex://",
    "file://",
    "urn:epc:id:",
    "urn:epc:tag:",
    "urn:epc:pat:",
    "urn:epc:raw:",
    "urn:epc:",
    "urn:nfc:",
];

pub(crate) const VCARD: &str = "text/vcard";
const OLD_VCARD: &str = "text/x-vcard";
pub(crate) const WIFI: &str = "application/vnd.wfa.wsc";
pub(crate) const BLUETOOTH: &str = "application/vnd.bluetooth.ep.oob";
pub(crate) const LOW_ENERGY: &str = "application/vnd.bluetooth.le.oob";
pub(crate) const ANDROID_APP: &str = "android.com:pkg";

/// What a record says to a phone.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Meaning<'m> {
    Nothing,
    Link(Text<'m>),
    Text {
        /// Such as `en` or `pt-BR`.
        language: Text<'m>,
        text: Text<'m>,
    },
    /// A link with a title and more, each a record in [`Meaning::inside`].
    Poster,
    Contact(Contact<'m>),
    Wifi(Wifi<'m>),
    Bluetooth(Bluetooth<'m>),
    /// The app that an Android phone opens, or offers to install.
    AndroidApp(Text<'m>),
    /// A file of this kind, or text of its own when the kind says so.
    Media(Text<'m>),
    /// Something of whoever has this name.
    External(Text<'m>),
    /// Of the NFC Forum or nobody, and not one that is known here.
    Unknown,
    /// It is one of those above, and does not say it right.
    Broken,
}

/// What a phone does with a link.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum LinkKind {
    Web,
    Call,
    Mail,
    ShortMessage,
    Place,
    Other,
}

/// A network, and what it takes to join it.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Wifi<'m> {
    pub name: Text<'m>,
    pub key: Option<Text<'m>>,
    pub security: Option<Security>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Security {
    Open,
    Wpa,
    Wpa2,
    /// Whichever of these two the phone has.
    WpaOrWpa2,
    WpaCompany,
    Wpa2Company,
    /// The number that the network has for it.
    Other(u16),
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Bluetooth<'m> {
    /// As people write it, from left to right.
    pub address: [u8; 6],
    pub name: Option<Text<'m>>,
    /// What kind of device it is, as Bluetooth numbers them.
    pub class: Option<u32>,
    pub is_low_energy: bool,
}

impl<'m> Meaning<'m> {
    pub(crate) fn of(record: &Record<'m>) -> Self {
        let kind = record.kind;
        match record.format {
            Format::Empty => Self::Nothing,
            Format::WellKnown if is_exactly(kind, b"U") => link(record.payload),
            Format::WellKnown if is_exactly(kind, b"T") => text(record.payload),
            Format::WellKnown if is_exactly(kind, b"Sp") => Self::Poster,
            Format::Media if kind.is(VCARD) || kind.is(OLD_VCARD) => Self::Contact(Contact(record.payload)),
            Format::Media if kind.is(WIFI) => wifi(record.payload).map_or(Self::Broken, Self::Wifi),
            Format::Media if kind.is(BLUETOOTH) => bluetooth(record.payload).map_or(Self::Broken, Self::Bluetooth),
            Format::Media if kind.is(LOW_ENERGY) => {
                let nothing = Bluetooth { address: [0; 6], name: None, class: None, is_low_energy: true };
                advertised(record.payload, nothing).map_or(Self::Broken, Self::Bluetooth)
            }
            Format::Media => Self::Media(kind.as_text()),
            Format::Link => Self::Link(kind.as_text()),
            Format::External if kind.is(ANDROID_APP) => Self::AndroidApp(record.payload.as_text()),
            Format::External => Self::External(kind.as_text()),
            Format::WellKnown | Format::Unknown => Self::Unknown,
            Format::Wrong => Self::Broken,
        }
    }
}

impl<'m> Record<'m> {
    /// The records of a [`Meaning::Poster`]. Any other has none.
    pub fn inside(&self) -> impl Iterator<Item = Record<'m>> + use<'m> {
        let is_poster = self.format == Format::WellKnown && is_exactly(self.kind, b"Sp");
        is_poster.then(|| self.payload.records()).into_iter().flatten()
    }
}

impl Text<'_> {
    /// What the link of a [`Meaning::Link`] is for.
    pub fn link_kind(&self) -> LinkKind {
        let kinds = [
            ("http://", LinkKind::Web),
            ("https://", LinkKind::Web),
            ("tel:", LinkKind::Call),
            ("mailto:", LinkKind::Mail),
            ("sms:", LinkKind::ShortMessage),
            ("smsto:", LinkKind::ShortMessage),
            ("geo:", LinkKind::Place),
        ];
        kinds.into_iter().find(|(start, _)| self.starts_with(start)).map_or(LinkKind::Other, |(_, kind)| kind)
    }
}

fn is_exactly(mut kind: Payload<'_>, name: &[u8]) -> bool {
    kind.by_ref().eq(name.iter().copied())
}

fn link(mut payload: Payload<'_>) -> Meaning<'_> {
    match payload.next() {
        // A number that nobody gave out says nothing.
        Some(prefix) => Meaning::Link(Text::after(PREFIXES.get(usize::from(prefix)).unwrap_or(&""), payload)),
        None => Meaning::Broken,
    }
}

fn text(mut payload: Payload<'_>) -> Meaning<'_> {
    let Some(status) = payload.next() else { return Meaning::Broken };
    let language = payload.split((status & 0x3F).into()).as_text();
    let text = if status & 0x80 != 0 { Text::utf_16(payload) } else { payload.as_text() };
    Meaning::Text { language, text }
}

fn wifi(payload: Payload<'_>) -> Option<Wifi<'_>> {
    const CREDENTIAL: u16 = 0x100E;
    const NAME: u16 = 0x1045;
    const KEY: u16 = 0x1027;
    const SECURITY: u16 = 0x1003;

    let next = |payload: &mut Payload<'_>| {
        let kind = u16::from_be_bytes(payload.take_bytes()?);
        Some((kind, usize::from(u16::from_be_bytes(payload.take_bytes()?))))
    };
    // Most have the network inside of another one, and some do not.
    let mut rest = payload;
    let mut inside = payload;
    while let Some((kind, length)) = next(&mut rest) {
        let value = rest.split(length);
        if kind == CREDENTIAL {
            inside = value;
            break;
        }
    }

    let (mut name, mut key, mut security) = (None, None, None);
    while let Some((kind, length)) = next(&mut inside) {
        let mut value = inside.split(length);
        match kind {
            NAME => name = Some(value.as_text()),
            KEY => key = Some(value.as_text()).filter(|key| !key.is_empty()),
            SECURITY => security = value.take_bytes().map(|bytes| Security::from(u16::from_be_bytes(bytes))),
            _ => {}
        }
    }
    Some(Wifi { name: name?, key, security })
}

impl From<u16> for Security {
    fn from(number: u16) -> Self {
        match number {
            0x0001 => Self::Open,
            0x0002 => Self::Wpa,
            0x0008 => Self::WpaCompany,
            0x0010 => Self::Wpa2Company,
            0x0020 => Self::Wpa2,
            0x0022 => Self::WpaOrWpa2,
            other => Self::Other(other),
        }
    }
}

impl From<Security> for u16 {
    fn from(security: Security) -> Self {
        match security {
            Security::Open => 0x0001,
            Security::Wpa => 0x0002,
            Security::WpaCompany => 0x0008,
            Security::Wpa2Company => 0x0010,
            Security::Wpa2 => 0x0020,
            Security::WpaOrWpa2 => 0x0022,
            Security::Other(other) => other,
        }
    }
}

fn bluetooth(mut payload: Payload<'_>) -> Option<Bluetooth<'_>> {
    // How long all of it is comes first, and the record knows that too.
    let _: [u8; 2] = payload.take_bytes()?;
    let mut address: [u8; 6] = payload.take_bytes()?;
    address.reverse();
    let found = Bluetooth { address, name: None, class: None, is_low_energy: false };
    Some(advertised(payload, found).unwrap_or(found))
}

/// What a device says about itself, in parts that each have their length and kind in front. None is when there was no address.
fn advertised<'m>(mut payload: Payload<'m>, mut found: Bluetooth<'m>) -> Option<Bluetooth<'m>> {
    let mut has_address = !found.is_low_energy;
    while let Some(length) = payload.next() {
        let mut value = payload.split(length.into());
        match value.next() {
            // The whole name is better than a short one.
            Some(0x09) => found.name = Some(value.as_text()),
            Some(0x08) if found.name.is_none() => found.name = Some(value.as_text()),
            Some(0x0D) => {
                found.class = value.take_bytes().map(|[low, middle, high]| u32::from_le_bytes([low, middle, high, 0]));
            }
            Some(0x1B) => {
                if let Some(mut address) = value.take_bytes() {
                    address.reverse();
                    (found.address, has_address) = (address, true);
                }
            }
            _ => {}
        }
    }
    has_address.then_some(found)
}
