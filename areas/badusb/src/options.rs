// SPDX-License-Identifier: GPL-3.0-only

//! What the person chose for all scripts, and who the device says it is with that.

use oxiflipper_badusb::{Identity, Settings};
use oxiflipper_design::Text;
use oxiflipper_hid::{Address, Name, Pairing, UsbIdentity};
use oxiflipper_ports::Me;
use oxiflipper_ui::Stays;
use oxiflipper_ui::{
    Both, Choice, Language, options,
    options::{Kind, Value},
};

use crate::{keyboards::LayoutName, words::*};

/// The way to the computer.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Stays)]
pub enum Way {
    #[default]
    Cable,
    Bluetooth,
}

impl Way {
    pub const fn other(self) -> Self {
        match self {
            Self::Cable => Self::Bluetooth,
            Self::Bluetooth => Self::Cable,
        }
    }
}

impl Way {
    pub fn words_of(self, language: Language) -> &'static str {
        self.words().of(language)
    }
}

impl Choice for Way {
    const ALL: &'static [Self] = &[Self::Cable, Self::Bluetooth];

    fn key(self) -> &'static str {
        match self {
            Self::Cable => "cable",
            Self::Bluetooth => "bluetooth",
        }
    }

    fn words(self) -> Both {
        match self {
            Self::Cable => CABLE,
            Self::Bluetooth => BLUETOOTH,
        }
    }
}

/// What the person does on both sides so that a computer knows the device.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Pair {
    Compare,
    Type,
    Accept,
}

impl Pair {
    const fn pairing(self) -> Pairing {
        match self {
            Self::Compare => Pairing::CompareCodes,
            Self::Type => Pairing::ShowCode,
            Self::Accept => Pairing::Open,
        }
    }
}

impl Choice for Pair {
    const ALL: &'static [Self] = &[Self::Compare, Self::Type, Self::Accept];

    fn key(self) -> &'static str {
        match self {
            Self::Compare => "compare",
            Self::Type => "type",
            Self::Accept => "accept",
        }
    }

    fn words(self) -> Both {
        match self {
            Self::Compare => COMPARE,
            Self::Type => TYPE_THERE,
            Self::Accept => JUST_YES,
        }
    }
}

/// So many digits of a number in base 16, or none at all, which is the usual one.
#[derive(Clone, PartialEq, Eq, Debug, Default, Stays)]
pub struct Digits<const COUNT: usize>(Text<COUNT>);

impl<const COUNT: usize> Digits<COUNT> {
    pub fn as_str(&self) -> &str {
        self.0.as_str()
    }

    /// There is none when it is the usual one, or when so many bytes are not what it has.
    pub fn bytes<const BYTES: usize>(&self) -> Option<[u8; BYTES]> {
        let (pairs, rest) = self.as_str().as_bytes().as_chunks::<2>();
        let mut bytes = [0; BYTES];
        if pairs.len() != BYTES || !rest.is_empty() {
            return None;
        }
        for (byte, pair) in bytes.iter_mut().zip(pairs) {
            *byte = u8::from_str_radix(str::from_utf8(pair).ok()?, 16).ok()?;
        }
        Some(bytes)
    }

    /// As the person typed them.
    pub fn given(text: &str) -> Self {
        Self(Text::whole(text).unwrap_or_default())
    }

    pub fn of(bytes: &[u8]) -> Self {
        let mut digits = Text::default();
        for byte in bytes {
            let _ = core::fmt::Write::write_fmt(&mut digits, format_args!("{byte:02X}"));
        }
        Self(digits)
    }
}

impl<const COUNT: usize> Value for Digits<COUNT> {
    const KIND: Kind = Kind::Text { most: COUNT };

    fn say(&self, give: &mut dyn FnMut(&str)) {
        give(self.as_str());
    }

    fn read(text: &str) -> Option<Self> {
        let is_whole = text.is_empty() || text.len() == COUNT && text.bytes().all(|digit| digit.is_ascii_hexdigit());
        Text::whole(text).filter(|_| is_whole).map(Self)
    }
}

options! {
    /// What is empty is the usual one.
    pub struct Options on "badusb.options" {
        /// By the name of its file, without the end: "pt-BR".
        pub layout: LayoutName = LayoutName::default() => KEYBOARD,
        pub by: Way = Way::Cable => CONNECT_BY,
        pub usb_maker: Text<31> = Text::default() => MAKER,
        pub usb_product: Text<31> = Text::default() => PRODUCT,
        /// Of the maker and then of the product: "046DC529".
        pub usb_numbers: Digits<8> = Digits::default() => USB_NUMBERS,
        pub bluetooth_name: Text<19> = Text::default() => BLUETOOTH_NAME,
        /// In the order in which people read it.
        pub bluetooth_address: Digits<12> = Digits::default() => ADDRESS,
        /// Whether the computer stays paired after the script.
        pub bluetooth_remember: bool = true => REMEMBER,
        pub bluetooth_pair: Pair = Pair::Compare => TO_PAIR,
        /// The path of the script that ran last. One whose path is longer than this is not kept.
        pub last: Text<96> = Text::default() => LAST_SCRIPT,
        /// The person said what is to happen with the scripts of the old folder.
        pub old_asked: bool = false => OLD_FOLDER_ASKED,
    }
}

/// Where Momentum has the layouts.
const LAYOUTS: &str = "/ext/badusb/assets/layouts/";

impl Options {
    /// Back to how it was, for one way to connect. Which way that is stays, and so does the keyboard.
    pub fn reset(&mut self, way: Way) {
        let first = Self::default();
        match way {
            Way::Cable => {
                (self.usb_maker, self.usb_product, self.usb_numbers) =
                    (first.usb_maker, first.usb_product, first.usb_numbers);
            }
            Way::Bluetooth => {
                (self.bluetooth_name, self.bluetooth_address) = (first.bluetooth_name, first.bluetooth_address);
                (self.bluetooth_remember, self.bluetooth_pair) = (first.bluetooth_remember, first.bluetooth_pair);
            }
        }
    }

    pub fn with_numbers(numbers: &str) -> Self {
        Self { usb_numbers: Digits::given(numbers), ..Self::default() }
    }

    /// The numbers that a computer sees.
    pub fn numbers(&self) -> [u16; 2] {
        let UsbIdentity { vendor, product, .. } = UsbIdentity::default();
        let usual = |number: [u8; 2], usual| match u16::from_be_bytes(number) {
            0 => usual,
            number => number,
        };
        self.usb_numbers
            .bytes()
            .map_or([vendor, product], |[a, b, c, d]| [usual([a, b], vendor), usual([c, d], product)])
    }

    /// As the file has it that Momentum reads.
    pub fn to_settings(&self) -> Settings {
        let layout = if self.layout.as_str().is_empty() { "en-US" } else { self.layout.as_str() };
        let mut path = Name::new(LAYOUTS);
        path.push(layout);
        path.push(".kl");
        let numbers = self.usb_numbers.bytes().map_or([0; 2], |[a, b, c, d]| [[a, b], [c, d]].map(u16::from_be_bytes));
        Settings {
            layout: path,
            is_bluetooth: self.by == Way::Bluetooth,
            remembers: self.bluetooth_remember,
            pairing: self.bluetooth_pair.pairing(),
            name: Name::new(self.bluetooth_name.as_str()),
            address: self.bluetooth_address.bytes().and_then(Address::chosen),
            maker: Name::new(self.usb_maker.as_str()),
            product: Name::new(self.usb_product.as_str()),
            numbers,
        }
    }

    /// A layout that is in another folder is not taken along.
    pub fn of_settings(settings: &Settings) -> Self {
        let layout = settings.layout.as_str().strip_prefix(LAYOUTS).and_then(|file| file.strip_suffix(".kl"));
        let [[a, b], [c, d]] = settings.numbers.map(u16::to_be_bytes);
        Self {
            layout: layout.filter(|layout| *layout != "en-US").and_then(Text::whole).unwrap_or_default(),
            by: if settings.is_bluetooth { Way::Bluetooth } else { Way::Cable },
            usb_maker: Text::of(settings.maker.as_str()),
            usb_product: Text::of(settings.product.as_str()),
            usb_numbers: if settings.numbers == [0; 2] { Digits::default() } else { Digits::of(&[a, b, c, d]) },
            bluetooth_name: Text::of(settings.name.as_str()),
            bluetooth_address: settings.address.map_or(Digits::default(), |address| Digits::of(&address.0)),
            bluetooth_remember: settings.remembers,
            bluetooth_pair: Pair::ALL
                .iter()
                .copied()
                .find(|pair| pair.pairing() == settings.pairing)
                .unwrap_or(Pair::Compare),
            ..Self::default()
        }
    }
}

/// An address that nobody bought has its two highest bits set, or no computer takes it.
pub fn made_valid([first, rest @ ..]: [u8; 6]) -> [u8; 6] {
    let mut bytes = [first | 0xC0, 0, 0, 0, 0, 0];
    for (byte, given) in bytes.iter_mut().skip(1).zip(rest) {
        *byte = given;
    }
    bytes
}

/// Who the person wants the device to be, for whoever does the work.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub struct Mine {
    pub way: Way,
    usb: UsbIdentity,
    address: Option<Address>,
    name: Name<19>,
    pairing: Pairing,
    remembers: bool,
}

impl Mine {
    pub fn of(options: &Options) -> Self {
        let [vendor, product] = options.numbers();
        Self {
            way: options.by,
            usb: UsbIdentity {
                vendor,
                product,
                manufacturer: Name::new(options.usb_maker.as_str()),
                name: Name::new(options.usb_product.as_str()),
            },
            address: options
                .bluetooth_address
                .bytes()
                .and_then(Address::chosen)
                .map(|Address(all)| Address(made_valid(all))),
            name: Name::new(options.bluetooth_name.as_str()),
            pairing: options.bluetooth_pair.pairing(),
            remembers: options.bluetooth_remember,
        }
    }

    /// The way that the script asks for with its identity, or the usual one.
    pub fn way(&self, identity: Option<&Identity>) -> Way {
        match identity {
            Some(Identity::Usb(_)) => Way::Cable,
            Some(Identity::Bluetooth { .. }) => Way::Bluetooth,
            None => self.way,
        }
    }

    /// What the script says about itself comes before what the person chose for all of them.
    pub fn me(&self, way: Way, identity: Option<&Identity>) -> Me {
        let Self { address, name, pairing, remembers, .. } = *self;
        match (way, identity) {
            (Way::Cable, Some(Identity::Usb(usb))) => Me::Cable(*usb),
            (Way::Cable, _) => Me::Cable(self.usb),
            (Way::Bluetooth, Some(Identity::Bluetooth { address: own, name: called })) => {
                let name = if called.is_empty() { name } else { *called };
                Me::Bluetooth { address: own.or(address), name, pairing, remembers }
            }
            (Way::Bluetooth, _) => Me::Bluetooth { address, name, pairing, remembers },
        }
    }
}
