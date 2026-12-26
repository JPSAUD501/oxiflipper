// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_files::{Data, Error, Fault, Field, Header, Kind, Line, List, Part, Reader, Value, header};
use oxiflipper_hid::{Address, Name, Pairing};

const KIND: &str = "Flipper BadUSB Settings File";
const KINDS: &[Kind<()>] = &[Kind { name: KIND, versions: 1..=1, kind: () }];

/// `.badkb.settings`, which Momentum has beside the scripts. What is empty is the usual one, which is why the numbers of
/// the cable are zeros and not those that a computer sees.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Settings {
    /// The path of the file of the layout. Momentum goes back to the usual one when there is no such file.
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

/// Reads the file in pieces of any size.
///
/// A line that is missing or wrong is as at first, and takes no other with it. The keys of those that could not be used
/// are said with what is wrong: [`Fault::Unknown`] is an option that Momentum does not have, and [`Fault::TooMany`] is
/// more than one value, of which the first counts.
#[derive(Debug)]
pub struct SettingsReading {
    lines: Reader,
    settings: Unfinished,
}

#[derive(Debug)]
struct Unfinished {
    header: Header<()>,
    line: u32,
    settings: Settings,
    /// The options that already had a line, a bit for each.
    seen: u16,
    error: Option<Error>,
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

    /// The options, in the order that Momentum writes them.
    const OPTIONS: [&str; 10] = [
        "layout",
        "interface",
        "ble_bonding",
        "ble_pairing",
        "ble_name",
        "ble_mac",
        "usb_manuf",
        "usb_product",
        "usb_vid",
        "usb_pid",
    ];

    /// Reads a file that is in memory as a whole.
    pub fn read(text: &[u8]) -> Result<Self, Error> {
        let mut file = SettingsReading::default();
        file.read(text, &mut |_, _| {});
        file.finish(&mut |_, _| {})
    }

    fn take(&mut self, field: &Field<'_>) -> Result<(), Fault> {
        let value = field.value;
        match field.key {
            "layout" => return text(&mut self.layout, value),
            "ble_name" => return text(&mut self.name, value),
            "usb_manuf" => return text(&mut self.maker, value),
            "usb_product" => return text(&mut self.product, value),
            "ble_bonding" => {
                let mut words = value.switches();
                self.remembers = next(&mut words)?;
                return end(words);
            }
            "ble_mac" => {
                let mut words = value.bytes();
                let mut address = [0; 6];
                for byte in &mut address {
                    *byte = next(&mut words)?;
                }
                self.address = Address::chosen(Address(address).reversed());
                return end(words);
            }
            _ => {}
        }
        let mut words = value.numbers::<u32>();
        let number = next(&mut words)?;
        let half = || u16::try_from(number).map_err(|_| Fault::OutOfRange);
        match field.key {
            "interface" if number > 1 => return Err(Fault::OutOfRange),
            "interface" => self.is_bluetooth = number == 1,
            "ble_pairing" => {
                let pairing = usize::try_from(number).ok().and_then(|at| PAIRINGS.get(at));
                self.pairing = *pairing.ok_or(Fault::OutOfRange)?;
            }
            "usb_vid" => self.numbers[0] = half()?,
            "usb_pid" => self.numbers[1] = half()?,
            _ => {}
        }
        end(words)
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

impl Default for SettingsReading {
    fn default() -> Self {
        let settings = Settings::default();
        let settings = Unfinished { header: Header::new(KINDS), line: 0, settings, seen: 0, error: None };
        Self { lines: Reader::new(), settings }
    }
}

impl SettingsReading {
    pub fn read(&mut self, mut piece: &[u8], say: &mut dyn FnMut(&str, Fault)) {
        while let Some(part) = self.lines.next(&mut piece) {
            self.settings.take(&part, say);
        }
    }

    /// The file is over. With an error it is not one of these files, and Momentum goes on as if there was none.
    pub fn finish(mut self, say: &mut dyn FnMut(&str, Fault)) -> Result<Settings, Error> {
        if let Some(part) = self.lines.finish() {
            self.settings.take(&part, say);
        }
        let Unfinished { header, line, settings, error, .. } = self.settings;
        let error = error.or(header.missing().map(|fault| Error { line, fault }));
        error.map_or(Ok(settings), Err)
    }
}

impl Unfinished {
    fn take(&mut self, part: &Part<'_>, say: &mut dyn FnMut(&str, Fault)) {
        self.line = part.place.line;
        if self.error.is_some() {
            return;
        }
        if self.header.missing().is_some() {
            self.error = self.header.read(part).err();
            return;
        }
        let Some(field) = part.field.filter(|_| part.is_first) else { return };
        let taken = match Settings::OPTIONS.iter().position(|key| *key == field.key) {
            None => Err(Fault::Unknown),
            Some(at) if self.seen & 1 << at != 0 => Err(Fault::TooMany),
            Some(at) => {
                self.seen |= 1 << at;
                self.settings.take(&field)
            }
        };
        if let Err(fault) = taken {
            say(field.key, fault);
        }
    }
}

/// As much of it as there is room for.
fn text<const ROOM: usize>(name: &mut Name<ROOM>, value: Value<'_>) -> Result<(), Fault> {
    *name = Name::new(value.beginning());
    let text = value.text().map_err(|error| error.fault)?;
    if name.as_str() == text { Ok(()) } else { Err(Fault::TooLong) }
}

fn next<T>(words: &mut List<'_, T>) -> Result<T, Fault> {
    words.next().ok_or(Fault::TooFew)?.map_err(|error| error.fault)
}

/// Momentum does not look at a word that comes after the last one it needs.
fn end<T>(mut words: List<'_, T>) -> Result<(), Fault> {
    if words.next().is_some() { Err(Fault::TooMany) } else { Ok(()) }
}
