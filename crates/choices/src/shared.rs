// SPDX-License-Identifier: GPL-3.0-only

//! The two files that both firmwares read and write, as the settings of the area that has them.

use crate::{Which, kept::Short};
use oxiflipper_badusb::{Settings, SettingsReading};
use oxiflipper_design::Text;
use oxiflipper_files::{Fault, Writer};
use oxiflipper_hid::{Address, Name, Pairing, RemoteSettings, RemoteSettingsReading};
use oxiflipper_ports::{Folder, Path};
use oxiflipper_storage::Error;

/// What is in it.
#[derive(Clone, PartialEq, Eq, Debug)]
#[expect(clippy::large_enum_variant, reason = "there is no heap, and one or two of these are there")]
pub enum Shared {
    BadUsb(Settings),
    Remote(RemoteSettings),
}

/// Room for any of them, as a text.
pub const ROOM: usize = 512;

/// Where Momentum has the layouts, and the one that is usual.
const LAYOUTS: &str = "/ext/badusb/assets/layouts/";
const USUAL: &str = "en-US";

const PAIRINGS: [(Pairing, &str); 3] =
    [(Pairing::CompareCodes, "compare"), (Pairing::ShowCode, "type"), (Pairing::Open, "accept")];

/// The settings that are in the file, by their names here.
const OF_BADUSB: &[&str] = &[
    "badusb.layout",
    "badusb.by",
    "badusb.usb_maker",
    "badusb.usb_product",
    "badusb.usb_numbers",
    "badusb.bluetooth_name",
    "badusb.bluetooth_address",
    "badusb.bluetooth_remember",
    "badusb.bluetooth_pair",
];

pub const fn names(which: Which) -> &'static [&'static str] {
    match which {
        Which::BadUsb => OF_BADUSB,
        Which::Remote => &["computer.name"],
    }
}

/// Where the file goes, in the folder that is made when it is missing.
pub const fn place(which: Which) -> Result<Path<'static>, Error> {
    match which {
        Which::BadUsb => const { Folder::new("badusb") }.path(".badkb.settings"),
        Which::Remote => const { Folder::new("apps_data/hid_ble") }.path(".bt_hid.cfg"),
    }
}

impl Shared {
    /// As on a device that has no such file.
    pub fn first(which: Which) -> Self {
        match which {
            Which::BadUsb => Self::BadUsb(Settings::default()),
            Which::Remote => Self::Remote(RemoteSettings { name: Name::EMPTY }),
        }
    }

    /// Takes what one of its settings is here.
    pub fn set(&mut self, name: &str, value: &str) {
        let settings = match self {
            Self::BadUsb(settings) => settings,
            Self::Remote(settings) => return settings.name = Name::new(value),
        };
        match name {
            "badusb.layout" => {
                settings.layout = Name::new(LAYOUTS);
                settings.layout.push(if value.is_empty() { USUAL } else { value });
                settings.layout.push(".kl");
            }
            "badusb.by" => settings.is_bluetooth = value == "bluetooth",
            "badusb.usb_maker" => settings.maker = Name::new(value),
            "badusb.usb_product" => settings.product = Name::new(value),
            "badusb.usb_numbers" => {
                let [a, b, c, d] = digits(value).unwrap_or_default();
                settings.numbers = [[a, b], [c, d]].map(u16::from_be_bytes);
            }
            "badusb.bluetooth_name" => settings.name = Name::new(value),
            "badusb.bluetooth_address" => settings.address = digits(value).and_then(Address::chosen),
            "badusb.bluetooth_remember" => settings.remembers = value == "on",
            "badusb.bluetooth_pair" => {
                if let Some((pairing, _)) = PAIRINGS.iter().find(|(_, key)| *key == value) {
                    settings.pairing = *pairing;
                }
            }
            _ => {}
        }
    }

    /// Gives each setting by its name here. A layout that is in another folder than Momentum's has none.
    pub fn each(&self, give: &mut dyn FnMut(&'static str, &str)) {
        let settings = match self {
            Self::BadUsb(settings) => settings,
            Self::Remote(RemoteSettings { name }) => return give("computer.name", name.as_str()),
        };
        let layout = settings.layout.as_str().strip_prefix(LAYOUTS).and_then(|file| file.strip_suffix(".kl"));
        if let Some(layout) = layout {
            give("badusb.layout", if layout == USUAL { "" } else { layout });
        }
        give("badusb.by", if settings.is_bluetooth { "bluetooth" } else { "cable" });
        give("badusb.usb_maker", settings.maker.as_str());
        give("badusb.usb_product", settings.product.as_str());
        let [vendor, product] = settings.numbers;
        let numbers = Text::<8>::from_format(format_args!("{vendor:04X}{product:04X}"));
        give("badusb.usb_numbers", if settings.numbers == [0; 2] { "" } else { numbers.as_str() });
        give("badusb.bluetooth_name", settings.name.as_str());
        let address = settings.address.map_or_else(Text::<12>::default, |Address([a, b, c, d, e, f])| {
            Text::from_format(format_args!("{a:02X}{b:02X}{c:02X}{d:02X}{e:02X}{f:02X}"))
        });
        give("badusb.bluetooth_address", address.as_str());
        give("badusb.bluetooth_remember", if settings.remembers { "on" } else { "off" });
        let pairing = PAIRINGS.iter().find(|(pairing, _)| *pairing == settings.pairing);
        give("badusb.bluetooth_pair", pairing.map_or("compare", |(_, key)| key));
    }

    /// The path of the layout that is not the usual one.
    pub fn layout(&self) -> Option<&str> {
        let Self::BadUsb(settings) = self else { return None };
        (settings.layout != Settings::default().layout).then(|| settings.layout.as_str())
    }

    pub fn forget_layout(&mut self) {
        if let Self::BadUsb(settings) = self {
            settings.layout = Settings::default().layout;
        }
    }

    /// Writes the file as Momentum does into a room of [`ROOM`] bytes, and says how long it is.
    pub fn write(&self, room: &mut [u8]) -> usize {
        match self {
            Self::BadUsb(settings) => settings.with_lines(|lines| Writer::new(lines.iter().copied()).fill(room)),
            Self::Remote(settings) => Writer::new(settings.lines().iter().copied()).fill(room),
        }
    }

    pub fn in_short(&self) -> u32 {
        let mut text = [0; ROOM];
        let length = self.write(&mut text);
        let mut short = Short::new();
        short.add(&text[..length]);
        short.sum()
    }
}

/// So many bytes, or none when it is anything else.
fn digits<const BYTES: usize>(text: &str) -> Option<[u8; BYTES]> {
    let (pairs, rest) = text.as_bytes().as_chunks::<2>();
    let mut bytes = [0; BYTES];
    if pairs.len() != BYTES || !rest.is_empty() {
        return None;
    }
    for (byte, pair) in bytes.iter_mut().zip(pairs) {
        *byte = u8::from_str_radix(str::from_utf8(pair).ok()?, 16).ok()?;
    }
    Some(bytes)
}

/// Reads one of them, in pieces of any size.
#[expect(clippy::large_enum_variant, reason = "there is no heap, and one of these is there")]
pub enum Reading {
    BadUsb(SettingsReading),
    Remote(RemoteSettingsReading),
}

impl Reading {
    pub fn new(which: Which) -> Self {
        match which {
            Which::BadUsb => Self::BadUsb(SettingsReading::default()),
            Which::Remote => Self::Remote(RemoteSettingsReading::default()),
        }
    }

    pub fn read(&mut self, piece: &[u8], say: &mut dyn FnMut(&str, Fault)) {
        match self {
            Self::BadUsb(reading) => reading.read(piece, say),
            Self::Remote(reading) => reading.read(piece, say),
        }
    }

    /// There is none when it is not such a file.
    pub fn finish(self, say: &mut dyn FnMut(&str, Fault)) -> Option<Shared> {
        match self {
            Self::BadUsb(reading) => reading.finish(say).ok().map(Shared::BadUsb),
            Self::Remote(reading) => reading.finish(say).ok().map(Shared::Remote),
        }
    }
}
