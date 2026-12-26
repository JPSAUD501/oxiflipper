// SPDX-License-Identifier: GPL-3.0-only

//! The files in which Momentum's apps for the board keep networks, accounts and settings.
//!
//! Each app looks for the network in one of these places, and most of them only there, so whoever changes it changes it in
//! all. Passwords are plain text in every one.
//!
//! | Where | What it is |
//! | --- | --- |
//! | [`NETWORK`] | Two files with one value: FlipSocial, FlipTelegram, FlipMap, FlipDownloader and Free Roam |
//! | [`SETTINGS`] | One file with several values, the network first: all the others |
//! | [`NETWORKS`] | The list of FlipWiFi |
//! | [`OWN_NETWORK`] | Two files with one value, beside the settings of the same app |

use core::str;

use oxiflipper_files::{Error, Fault};

use crate::{Network, Secret, Word};

/// The name and the password of the network.
pub const NETWORK: [&str; 2] =
    ["/ext/apps_data/flipper_http/data/wifi_ssid.txt", "/ext/apps_data/flipper_http/data/wifi_pass.txt"];
/// The name and the password of the account that FlipSocial, FlipMap and Free Roam share.
pub const ACCOUNT: [&str; 2] =
    ["/ext/apps_data/flipper_http/data/user_name.txt", "/ext/apps_data/flipper_http/data/user_pass.txt"];
/// Where FlipWiFi writes the network that a person chose. The one of FlipSocial is of an old version, and only FlipWorld
/// still reads it.
pub const SETTINGS: [&str; 8] = [
    "/ext/apps_data/flip_wifi/settings.bin",
    "/ext/apps_data/flip_store/settings.bin",
    "/ext/apps_data/flip_social/settings.bin",
    "/ext/apps_data/flip_trader/settings.bin",
    "/ext/apps_data/flip_weather/settings.bin",
    "/ext/apps_data/flip_library/settings.bin",
    "/ext/apps_data/web_crawler/settings.bin",
    "/ext/apps_data/flip_world/settings.bin",
];
/// The networks that FlipWiFi knows.
pub const NETWORKS: &str = "/ext/apps_data/flip_wifi/data/wifi_list.txt";
/// The network of FlipWiFi, Web Crawler and FlipWorld, once more.
pub const OWN_NETWORK: [[&str; 2]; 3] = [
    ["/ext/apps_data/flip_wifi/data/wifi-ssid.txt", "/ext/apps_data/flip_wifi/data/wifi-password.txt"],
    ["/ext/apps_data/web_crawler/data/wifi-ssid.txt", "/ext/apps_data/web_crawler/data/wifi-password.txt"],
    ["/ext/apps_data/flip_world/data/WiFi-SSID.txt", "/ext/apps_data/flip_world/data/WiFi-Password.txt"],
];
/// FlipWiFi knows this many networks at most.
pub const MOST_NETWORKS: usize = 25;

const SSID: &[u8] = b"{\"ssid\":\"";
const PASSWORD: &str = "\",\"password\":\"";
/// Two words and what is around them.
const ENTRY: usize = SSID.len() + PASSWORD.len() + 2 * Word::MOST + 2;

const fn wrong(line: u32, fault: Fault) -> Error {
    Error { line, fault }
}

/// Reads a file with one value. Momentum's apps end it with a NUL. One that a person made has none, and maybe the end of a
/// line.
pub fn read_value(file: &[u8]) -> Result<&str, Error> {
    let text = file.strip_suffix(b"\0").unwrap_or(file);
    let text = str::from_utf8(text).map_err(|_| wrong(1, Fault::NotText))?;
    Ok(text.trim_end_matches(['\r', '\n']))
}

/// The bytes of a file with one value.
pub fn value_file(text: &str) -> Pieces<'_, impl Iterator<Item = Piece<'_>>> {
    Pieces::new([Piece::Bytes(text.as_bytes()), Piece::Bytes(b"\0")].into_iter())
}

/// Reads the values of a `settings.bin`, in their order. After something wrong there is nothing more.
#[derive(Clone)]
pub struct Values<'a> {
    rest: &'a [u8],
}

impl<'a> Values<'a> {
    pub const fn new(file: &'a [u8]) -> Self {
        Self { rest: file }
    }

    /// What was not read yet, as it is in the file.
    pub const fn rest(&self) -> &'a [u8] {
        self.rest
    }

    /// The network, which comes first in all of them.
    pub fn network(&mut self) -> Result<Network, Error> {
        let mut word = |key| {
            let text = self.next().ok_or(wrong(1, Fault::Missing(key)))??;
            Word::new(text).ok_or(wrong(1, Fault::TooLong))
        };
        Ok(Network { name: word("ssid")?, password: Secret::new(word("password")?) })
    }

    fn value(&mut self) -> Option<Result<&'a str, Error>> {
        let (length, rest) = self.rest.split_first_chunk::<4>()?;
        // It counts the NUL at the end.
        let (text, rest) = rest.split_at_checked(u32::from_le_bytes(*length) as usize)?;
        let text = text.strip_suffix(b"\0")?;
        self.rest = rest;
        Some(str::from_utf8(text).map_err(|_| wrong(1, Fault::NotText)))
    }
}

impl<'a> Iterator for Values<'a> {
    type Item = Result<&'a str, Error>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.rest.is_empty() {
            return None;
        }
        let value = self.value().unwrap_or(Err(wrong(1, Fault::TooFew)));
        if value.is_err() {
            self.rest = &[];
        }
        Some(value)
    }
}

/// The bytes of a `settings.bin` with these values, and after them what is in `rest` already.
pub fn values_file<'a>(values: &'a [&'a str], rest: &'a [u8]) -> Pieces<'a, impl Iterator<Item = Piece<'a>>> {
    let pieces = values.iter().flat_map(|value| {
        let length = (value.len() as u32 + 1).to_le_bytes();
        [Piece::Length(length), Piece::Bytes(value.as_bytes()), Piece::Bytes(b"\0")]
    });
    Pieces::new(pieces.chain([Piece::Bytes(rest)]))
}

/// The bytes of a `settings.bin` with another network. What else the app keeps in it stays as it is, and `old` may be
/// empty.
pub fn settings_file<'a>(network: &'a Network, old: &'a [u8]) -> Pieces<'a, impl Iterator<Item = Piece<'a>>> {
    let mut values = Values::new(old);
    let _ = (values.next(), values.next());
    let length = |text: &str| Piece::Length((text.len() as u32 + 1).to_le_bytes());
    let (name, password) = (network.name.as_str(), network.password.expose());
    let pieces = [
        length(name),
        Piece::Bytes(name.as_bytes()),
        Piece::Bytes(b"\0"),
        length(password),
        Piece::Bytes(password.as_bytes()),
        Piece::Bytes(b"\0"),
        Piece::Bytes(values.rest()),
    ];
    Pieces::new(pieces.into_iter())
}

/// Reads the list of FlipWiFi, which comes in pieces of any size.
///
/// It looks like JSON and is none: a quote in a name or in a password is there as it is. So what ends them is what is
/// between two of them, and the same goes for the list that [`networks_file`] writes, because FlipWiFi reads it.
pub struct Networks {
    entry: [u8; ENTRY],
    length: usize,
    line: u32,
    is_list: bool,
}

impl Networks {
    pub const fn new() -> Self {
        Self { entry: [0; ENTRY], length: 0, line: 1, is_list: false }
    }

    /// The next network, in the order of the file, and takes what it read off `text`. None is that all was read. After one
    /// that is wrong the others still come.
    pub fn next(&mut self, text: &mut &[u8]) -> Option<Result<Network, Error>> {
        while let Some((&byte, rest)) = text.split_first() {
            *text = rest;
            let line = self.line;
            self.line += u32::from(byte == b'\n');
            // A password can have the end of an entry in it, but not with this after it.
            if matches!(byte, b',' | b'\r' | b'\n' | b']') && self.entry[..self.length].ends_with(b"\"}") {
                let entry = Self::read(&self.entry[..self.length]);
                self.length = 0;
                return Some(entry.map_err(|fault| wrong(line, fault)));
            }
            self.is_list |= byte == b's' && &self.entry[..self.length] == b"{\"ssid";
            let expected = SSID.get(self.length);
            if expected.is_some_and(|expected| *expected != byte) {
                self.length = 0;
                if byte != SSID[0] {
                    continue;
                }
            }
            if self.length == self.entry.len() {
                self.length = 0;
                return Some(Err(wrong(line, Fault::TooLong)));
            }
            self.entry[self.length] = byte;
            self.length += 1;
        }
        None
    }

    /// Whether that was all of a list.
    pub fn finish(&self) -> Result<(), Error> {
        if !self.is_list {
            Err(wrong(1, Fault::OtherKind))
        } else if self.length > 0 {
            Err(wrong(self.line, Fault::Missing("}")))
        } else {
            Ok(())
        }
    }

    fn read(entry: &[u8]) -> Result<Network, Fault> {
        let entry = str::from_utf8(entry).map_err(|_| Fault::NotText)?;
        let words = entry.get(SSID.len()..entry.len() - 2).unwrap_or_default();
        let (name, password) = words.split_once(PASSWORD).ok_or(Fault::Missing("password"))?;
        let word = |text| Word::new(text).ok_or(Fault::TooLong);
        Ok(Network { name: word(name)?, password: Secret::new(word(password)?) })
    }
}

impl Default for Networks {
    fn default() -> Self {
        Self::new()
    }
}

/// The bytes of the list of FlipWiFi, in this order. None when there are more than [`MOST_NETWORKS`]: it would lose the
/// others without a word.
pub fn networks_file(networks: &[Network]) -> Option<Pieces<'_, impl Iterator<Item = Piece<'_>>>> {
    let text = |text: &'static str| Piece::Bytes(text.as_bytes());
    let entries = networks.iter().enumerate().flat_map(move |(at, network)| {
        [
            text(if at == 0 { "" } else { ",\n" }),
            Piece::Bytes(SSID),
            Piece::Bytes(network.name.as_str().as_bytes()),
            text(PASSWORD),
            Piece::Bytes(network.password.expose().as_bytes()),
            text("\"}"),
        ]
    });
    let pieces = [text("{\"ssids\":[\n")].into_iter().chain(entries).chain([text("\n]}")]);
    (networks.len() <= MOST_NETWORKS).then(|| Pieces::new(pieces))
}

/// A part of a file.
#[derive(Clone, Copy)]
pub enum Piece<'a> {
    Bytes(&'a [u8]),
    Length([u8; 4]),
}

/// A file to write, for `Files::save` of the kit.
pub struct Pieces<'a, I> {
    pieces: I,
    now: Option<Piece<'a>>,
    /// How much of it was given already.
    skip: usize,
}

impl<'a, I: Iterator<Item = Piece<'a>>> Pieces<'a, I> {
    fn new(mut pieces: I) -> Self {
        Self { now: pieces.next(), pieces, skip: 0 }
    }

    /// Puts what comes next at the start of `out`, and says how much. None of it is the end.
    pub fn fill(&mut self, out: &mut [u8]) -> usize {
        let mut written = 0;
        while let Some(piece) = &self.now
            && written < out.len()
        {
            let bytes = match piece {
                Piece::Bytes(bytes) => &bytes[self.skip..],
                Piece::Length(bytes) => &bytes[self.skip..],
            };
            let fits = bytes.len().min(out.len() - written);
            out[written..written + fits].copy_from_slice(&bytes[..fits]);
            written += fits;
            self.skip += fits;
            if fits == bytes.len() {
                self.now = self.pieces.next();
                self.skip = 0;
            }
        }
        written
    }
}
