// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_files::{Data, Error, Field, Header, Kind, Line, header, parts};
use oxiflipper_hid::{Address, Name, Pairing};

const KIND: &str = "Flipper BadUSB Settings File";
const KINDS: &[Kind<()>] = &[Kind { name: KIND, versions: 1..=1, kind: () }];

/// `.badkb.settings`, which Momentum has beside the scripts. What is empty is the usual one, which is why the numbers of
/// the cable are zeros and not those that a computer sees.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Settings {
    /// The path of the file of the layout.
    pub layout: Name<{ Self::LONGEST_PATH }>,
    /// And not by the cable.
    pub is_bluetooth: bool,
    /// Whether a computer stays paired after the script.
    pub remembers: bool,
    pub pairing: Pairing,
    pub name: Name<19>,
    pub address: Option<Address>,
    pub maker: Name<31>,
    pub product: Name<31>,
    /// Of the maker, and of the product.
    pub numbers: [u16; 2],
}

/// As the file counts them.
const PAIRINGS: [Pairing; 3] = [Pairing::Open, Pairing::ShowCode, Pairing::CompareCodes];

impl Default for Settings {
    fn default() -> Self {
        Self {
            layout: Name::new("/ext/badusb/assets/layouts/en-US.kl"),
            is_bluetooth: false,
            remembers: true,
            pairing: Pairing::CompareCodes,
            name: Name::EMPTY,
            address: None,
            maker: Name::EMPTY,
            product: Name::EMPTY,
            numbers: [0; 2],
        }
    }
}

impl Settings {
    pub const LONGEST_PATH: usize = 128;

    /// A line that is missing or wrong is as at first, and takes no other with it.
    pub fn read(text: &[u8]) -> Result<Self, Error> {
        let mut settings = Self::default();
        let mut file = Header::new(KINDS);
        let mut last = 0;
        parts(text, |part| {
            last = part.place.line;
            if file.missing().is_some() {
                return file.read(&part).map(|_| ());
            }
            if let Some(field) = part.field {
                settings.take(&field);
            }
            Ok(())
        })?;
        file.missing().map_or(Ok(settings), |fault| Err(Error { line: last, fault }))
    }

    fn take(&mut self, field: &Field<'_>) {
        let value = field.value;
        let number = || value.numbers::<u32>().one().ok();
        let half = || number().and_then(|number| u16::try_from(number).ok()).unwrap_or(0);
        match field.key {
            "layout" => self.layout = Name::new(value.beginning()),
            "interface" => self.is_bluetooth = number() == Some(1),
            "ble_bonding" => self.remembers = value.switches().one().unwrap_or(true),
            "ble_pairing" => {
                let at = number().and_then(|number| usize::try_from(number).ok());
                self.pairing = at.and_then(|at| PAIRINGS.get(at).copied()).unwrap_or(Pairing::CompareCodes);
            }
            "ble_name" => self.name = Name::new(value.beginning()),
            "ble_mac" => {
                let bytes = value.bytes().all::<6>().ok();
                self.address = bytes.and_then(|bytes| Address::chosen(Address(bytes).reversed()));
            }
            "usb_manuf" => self.maker = Name::new(value.beginning()),
            "usb_product" => self.product = Name::new(value.beginning()),
            "usb_vid" => self.numbers[0] = half(),
            "usb_pid" => self.numbers[1] = half(),
            _ => {}
        }
    }

    /// Gives the lines of the file, in the order of Momentum, which reads them from the first on.
    pub fn with_lines<T>(&self, give: impl FnOnce(&[Line<'_>]) -> T) -> T {
        let [kind, version] = header(KIND, 1);
        let pairing = PAIRINGS.iter().zip(0..).find(|(way, _)| **way == self.pairing).map_or(2, |(_, at)| at);
        let address = self.address.map_or([0; 6], Address::reversed);
        let [vendor, product] = self.numbers.map(u32::from);
        give(&[
            kind,
            version,
            Line::Field("layout", Data::Text(self.layout.as_str())),
            Line::Field("interface", Data::Number(self.is_bluetooth.into())),
            Line::Field("ble_bonding", Data::Switch(self.remembers)),
            Line::Field("ble_pairing", Data::Number(pairing)),
            Line::Field("ble_name", Data::Text(self.name.as_str())),
            Line::Field("ble_mac", Data::Bytes(&address)),
            Line::Field("usb_manuf", Data::Text(self.maker.as_str())),
            Line::Field("usb_product", Data::Text(self.product.as_str())),
            Line::Field("usb_vid", Data::Number(vendor)),
            Line::Field("usb_pid", Data::Number(product)),
        ])
    }
}
