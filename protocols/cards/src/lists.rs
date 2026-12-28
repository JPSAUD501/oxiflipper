// SPDX-License-Identifier: GPL-3.0-only

//! The long lists, which live on the SD card: the names of stations, of who makes chips, and of bank cards, countries and
//! currencies.
//!
//! They are the files in the folder `lists` of this crate, and have 98 KB in all. Each [`List`] says where it goes. The
//! three for bank cards and the one of the makers are Momentum's own, in the place where it looks for them, so a person
//! can have added to them. They begin with their kind and their version, and one that begins in another way is of no use,
//! as in Momentum. The stations are those that Metroflip has in 109 files, here with one line for each in one file for each network. What it
//! writes twice is only here once, as it only finds the first.
//!
//! A [`Lookup`] looks for one name. It gets the text of the list in pieces of any size, and keeps nothing of it but the
//! name.

use core::fmt::{self, Write};
use core::str;

use oxiflipper_nfc::Bytes;
use oxiflipper_stays::Stays;

use crate::calypso::navigo::{self, Transport};
use crate::felica::japan::{Railway, Station};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum List {
    /// The names of bank cards by the number of their application, 4,742 bytes.
    Applications,
    /// Countries by their number in ISO 3166, 2,565 bytes.
    Countries,
    /// Currencies by their number in ISO 4217, 1,757 bytes.
    Currencies,
    /// Who makes chips, by the number that ISO/IEC 7816-6 gives to each, 3,752 bytes. It is the first byte of the number
    /// of a card, or the second one behind E0.
    Makers,
    /// The stations of Navigo, 38,439 bytes.
    Paris,
    /// The stations of Suica and its like, 46,244 bytes.
    Japan,
}

impl List {
    pub const fn path(self) -> &'static str {
        match self {
            Self::Applications => "/ext/nfc/assets/aid.nfc",
            Self::Countries => "/ext/nfc/assets/country_code.nfc",
            Self::Currencies => "/ext/nfc/assets/currency_code.nfc",
            Self::Makers => "/ext/nfc/assets/vendors.nfc",
            Self::Paris => "/ext/apps_assets/metroflip/navigo.csv",
            Self::Japan => "/ext/apps_assets/metroflip/suica.csv",
        }
    }

    /// What the list begins with.
    const fn head(self) -> &'static [u8] {
        match self {
            Self::Applications | Self::Countries | Self::Currencies => b"Filetype: Flipper EMV resources\nVersion: 1\n",
            Self::Makers => b"Filetype: NFC Vendors\nVersion: 1\n",
            Self::Paris | Self::Japan => b"",
        }
    }
}

/// The longest beginning of a line is that of an application with 16 bytes.
const LONGEST_KEY: usize = 34;
const LONGEST_NAME: usize = 80;

#[derive(Clone, Debug)]
pub struct Lookup {
    list: List,
    key: Bytes<LONGEST_KEY>,
    name: Bytes<LONGEST_NAME>,
    state: State,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum State {
    /// So many bytes are those of the head of the list.
    Head(usize),
    /// It begins like no list of its kind.
    OtherList,
    /// So many bytes of the line are those of the key.
    Same(usize),
    OtherLine,
    Name,
    Found,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct StationOfJapan<'a> {
    pub name: &'a str,
    pub line: &'a str,
    /// None is a line of which nobody knows more than its name.
    pub railway: Option<&'static Railway>,
    /// What comes after the letters of the line.
    pub number: Option<u8>,
    /// Three letters that JR gives to its large stations.
    pub letters: Option<&'a str>,
}

impl Lookup {
    fn new(list: List, key: fmt::Arguments<'_>) -> Self {
        let state = if list.head().is_empty() { State::Same(0) } else { State::Head(0) };
        let mut lookup = Self { list, key: Bytes::new(), name: Bytes::new(), state };
        // A key that does not fit is one that no line has.
        if Key(&mut lookup.key).write_fmt(key).is_err() || lookup.key.is_cut() {
            lookup.key.clear();
            lookup.key.push(b'\n');
        }
        lookup
    }

    /// What a bank card is called by those who made its application.
    pub fn application(id: &[u8]) -> Self {
        struct Hex<'a>(&'a [u8]);
        impl fmt::Display for Hex<'_> {
            fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
                self.0.iter().try_for_each(|byte| write!(out, "{byte:02X}"))
            }
        }
        Self::new(List::Applications, format_args!("{}: ", Hex(id)))
    }

    /// The three letters of a country, by its number with two decimal digits in each byte, as a bank card has it.
    pub fn country(code: u16) -> Self {
        Self::new(List::Countries, format_args!("{code:04X}: "))
    }

    /// The three letters of a currency, in the same way.
    pub fn currency(code: u16) -> Self {
        Self::new(List::Currencies, format_args!("{code:04X}: "))
    }

    /// Who made a chip, with the country.
    pub fn maker(code: u8) -> Self {
        Self::new(List::Makers, format_args!("{code}: "))
    }

    /// The station of a metro, a train or a tram. Nobody has a list of the stops of buses.
    pub fn station_of_paris(event: &navigo::Event) -> Option<Self> {
        let navigo::Place { group, station, part } = event.place?;
        Some(match event.transport? {
            Transport::Metro => Self::new(List::Paris, format_args!("metro,{group},{station},")),
            Transport::CommuterTrain => Self::new(List::Paris, format_args!("train,{group},{station},{part},")),
            Transport::Tram => Self::new(List::Paris, format_args!("tram,{group},{station},{part},")),
            _ => return None,
        })
    }

    /// The part of the city that a station of the metro is in. For trains it is [`navigo::Event::sector`].
    pub fn sector_of_paris(event: &navigo::Event) -> Option<Self> {
        let place = event.place.filter(|_| event.transport == Some(Transport::Metro))?;
        Some(Self::new(List::Paris, format_args!("metro,{},0,", place.group)))
    }

    pub fn station_of_japan(station: Station) -> Self {
        let Station { area, line, station } = station;
        Self::new(List::Japan, format_args!("{area},{line:02X},{station:02X},"))
    }

    /// Where to look.
    pub fn list(&self) -> List {
        self.list
    }

    /// Takes the next piece of the list, and says whether it wants more.
    pub fn read(&mut self, text: &[u8]) -> bool {
        for byte in text.iter().filter(|byte| **byte != b'\r') {
            self.state = match (self.state, *byte) {
                (State::Found | State::OtherList, _) => return false,
                (State::Head(count), byte) if self.list.head().get(count) == Some(&byte) => {
                    if count + 1 == self.list.head().len() { State::Same(0) } else { State::Head(count + 1) }
                }
                (State::Head(_), _) => State::OtherList,
                (State::Name, b'\n') => State::Found,
                (State::Name, byte) => {
                    self.name.push(byte);
                    State::Name
                }
                (_, b'\n') => State::Same(0),
                (State::Same(count), byte) if self.key.get(count) == Some(&byte) => {
                    if count + 1 == self.key.len() {
                        State::Name
                    } else {
                        State::Same(count + 1)
                    }
                }
                _ => State::OtherLine,
            };
        }
        !matches!(self.state, State::Found | State::OtherList)
    }

    /// Whether what was read is a list of the kind that it should be.
    pub fn is_right(&self) -> bool {
        !matches!(self.state, State::Head(_) | State::OtherList)
    }

    /// What the rest of the line is, once all was read.
    pub fn found(&self) -> Option<&str> {
        if !matches!(self.state, State::Found | State::Name) {
            return None;
        }
        str::from_utf8(&self.name).ok()
    }

    /// The same for a [station of Japan](Self::station_of_japan), with what else its line says.
    pub fn found_in_japan(&self) -> Option<StationOfJapan<'_>> {
        let mut parts = self.found()?.split(',');
        let line = parts.next()?;
        let name = parts.next()?;
        let code = self.key.get(2..4).and_then(|code| str::from_utf8(code).ok())?;
        Some(StationOfJapan {
            name,
            line,
            railway: Railway::find(u8::from_str_radix(code, 16).ok()?, line),
            number: parts.next().and_then(|number| number.parse().ok()).filter(|number| *number != 0),
            letters: parts.next().filter(|letters| !letters.is_empty()),
        })
    }
}

struct Key<'a>(&'a mut Bytes<LONGEST_KEY>);

impl Write for Key<'_> {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        self.0.extend(text.as_bytes());
        Ok(())
    }
}
