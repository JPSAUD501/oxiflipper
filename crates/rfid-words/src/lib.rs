// SPDX-License-Identifier: GPL-3.0-only

//! What a card of 125 kHz says, in words that a person reads.
//!
//! [`oxiflipper_rfid`] knows what a card says as numbers, and has no words. Here each of them has a name, in both
//! languages, for the screens and the apps alike. The kind of the card and its maker are names already, and
//! [`Protocol`](oxiflipper_rfid::Protocol) has them.
//!
//! ```
//! use oxiflipper_rfid::{Card, Protocol};
//! use oxiflipper_rfid_words::{Style, brief, details, uid};
//!
//! let card = Card::new(Protocol::IoProx, &[0x65, 0x01, 0x05, 0x39]).unwrap();
//! let english = Style { words: |words| words.english, is_metric: true };
//! let portuguese = Style { words: |words| words.portuguese, is_metric: true };
//! assert_eq!(brief(&card, english).to_string(), "Facility: 101, Number: 1337");
//! assert_eq!(details(&card, portuguese).to_string(), "Instalação: 101\nNúmero: 1337\nVersão: 1");
//! assert_eq!(uid(&card).to_string(), "65 01 05 39");
//! ```

#![no_std]
#![forbid(unsafe_code)]

use core::fmt::{self, Display, Formatter};

use oxiflipper_rfid::{Card, Clock, Facts, HidProx, NexwatchKind, Numbers, RadioKey, RadioKeyLength, Temperature};

/// The same in both languages.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Words {
    pub english: &'static str,
    pub portuguese: &'static str,
}

/// How a person wants to read it.
#[derive(Clone, Copy, Debug)]
pub struct Style {
    /// Picks the language. A screen and an app each have a type of their own for it.
    pub words: fn(Words) -> &'static str,
    /// Degrees Celsius, and not Fahrenheit.
    pub is_metric: bool,
}

/// One thing that a card says.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Fact {
    pub words: Words,
    pub value: Value,
    /// Whether it is one of the few that tell this card from another one.
    pub is_main: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Value {
    /// With zeros in front, up to this many digits.
    Number(u64, u8),
    /// In base 16, with zeros in front, up to this many digits.
    Hex(u128, u8),
    Name(&'static str),
    Words(Words),
    Temperature(Temperature),
}

const fn words(english: &'static str, portuguese: &'static str) -> Words {
    Words { english, portuguese }
}

// What a fact is called has one line on a display that is held upright, which is some eleven letters.

pub const FACILITY: Words = words("Facility", "Instalação");
pub const NUMBER: Words = words("Number", "Número");
pub const REGION: Words = words("Region", "Região");
pub const COUNTRY: Words = words("Country", "País");
pub const VERSION: Words = words("Version", "Versão");
/// How often the card was made again.
pub const ISSUE: Words = words("Issue", "Via");
/// How many bits the card has for the door.
pub const BITS: Words = words("Bits", "Bits");
pub const DATA: Words = words("Data", "Dados");
/// Ten digits, as many cards have it on them.
pub const PRINTED: Words = words("Printed", "Impresso");
/// Eight digits, as others have it.
pub const PRINTED_SHORT: Words = words("Short form", "Forma curta");
/// How long a bit takes, in waves of the field.
pub const WAVES: Words = words("Waves/bit", "Ondas/bit");
pub const ENDING: Words = words("Ending", "Final");
/// What is the same in every card of the kind.
pub const MARK: Words = words("Mark", "Marca");
pub const INTERNAL: Words = words("Internal", "Interno");
pub const KIND: Words = words("Type", "Tipo");
pub const MODE: Words = words("Mode", "Modo");
pub const KEY: Words = words("Key", "Chave");
pub const PROFILE: Words = words("Profile", "Perfil");
pub const YEAR: Words = words("Year", "Ano");
pub const ANIMAL: Words = words("Animal", "Animal");
pub const TEMPERATURE: Words = words("Temperature", "Temperatura");
/// How often the animal got another chip.
pub const REPLACED: Words = words("Replaced", "Trocas");
pub const MORE_DATA: Words = words("More data", "Mais dados");
pub const ADVANCED: Words = words("Advanced", "Avançado");
/// The bits that each country uses as it wants.
pub const OF_THE_COUNTRY: Words = words("Local bits", "Bits locais");
pub const RESERVED: Words = words("Reserved", "Reservado");
pub const PARITY: Words = words("Parity", "Paridade");
pub const CHECKSUM: Words = words("Checksum", "Soma");

const YES: Words = words("Yes", "Sim");
const NO: Words = words("No", "Não");
/// Of a parity and of a checksum.
const RIGHT: Words = words("Right", "Certa");
const WRONG: Words = words("Wrong", "Errada");
const UNKNOWN: Words = words("Unknown", "Desconhecido");
const POINT: Words = words(".", ",");

/// The most that a card says beside its checks.
const MOST: usize = 9;

type Room = [Option<Fact>; MOST];

/// Everything that a card says, the main things first, and at the end whether it adds up.
pub fn facts(card: &Card) -> impl Iterator<Item = Fact> {
    let checks = card.checks();
    let parity = checks.parity.map(|is_right| check(PARITY, is_right));
    let checksum = checks.checksum.map(|sum| check(CHECKSUM, sum.found == sum.right));
    said(card).into_iter().chain([parity, checksum]).flatten()
}

/// All of it, with a line for each thing.
pub fn details(card: &Card, style: Style) -> impl Display {
    Text { card: *card, style, between: "\n", is_brief: false }
}

/// What tells this card from another one, in one line.
pub fn brief(card: &Card, style: Style) -> impl Display {
    Text { card: *card, style, between: ", ", is_brief: true }
}

/// The bytes that the card has, whatever they mean.
pub fn uid(card: &Card) -> impl Display {
    Uid(*card)
}

fn said(card: &Card) -> Room {
    match card.facts() {
        Facts::Em4100(clock, em) => {
            let waves: u8 = match clock {
                Clock::Rf64 => 64,
                Clock::Rf32 => 32,
                Clock::Rf16 => 16,
            };
            all([
                main(FACILITY, padded(em.facility, 3)),
                main(NUMBER, padded(em.number, 5)),
                more(PRINTED, padded(em.long(), 10)),
                more(PRINTED_SHORT, padded(em.short(), 8)),
                more(WAVES, plain(waves)),
            ])
        }
        Facts::Electra(em, [first, second, last]) => all([
            main(FACILITY, padded(em.facility, 3)),
            main(NUMBER, padded(em.number, 5)),
            more(PRINTED, padded(em.long(), 10)),
            more(PRINTED_SHORT, padded(em.short(), 8)),
            main(ENDING, hex(u32::from_be_bytes([0, first, second, last]), 6)),
        ]),
        Facts::H10301(card) => all([main(FACILITY, plain(card.facility)), main(NUMBER, plain(card.number))]),
        Facts::Idteck(card) => all([main(NUMBER, hex(card.number, 8)), more(MARK, hex(card.mark, 8))]),
        Facts::Indala26(card) => all([main(FACILITY, plain(card.facility)), main(NUMBER, plain(card.number))]),
        Facts::IoProx(card) => all([
            main(FACILITY, plain(card.facility)),
            main(NUMBER, plain(card.number)),
            more(VERSION, plain(card.version)),
        ]),
        Facts::Awid(awid) => door(awid.numbers(), awid.length, bytes(card.data())),
        Facts::FdxA(chip) => all([main(NUMBER, bytes(&chip.id))]),
        Facts::FdxB(chip) => all([
            main(COUNTRY, padded(chip.country, 3)),
            main(NUMBER, padded(chip.national, 12)),
            more(ANIMAL, yes(chip.is_animal)),
            chip.temperature().and_then(|temperature| more(TEMPERATURE, Value::Temperature(temperature))),
            more(REPLACED, plain(chip.replacement)),
            more(MORE_DATA, yes(chip.has_data)),
            more(ADVANCED, yes(chip.is_advanced)),
            more(OF_THE_COUNTRY, plain(chip.user)),
            more(RESERVED, plain(chip.reserved)),
        ]),
        Facts::HidProx(HidProx::Known(wiegand)) => {
            let data = hex(wiegand.bits(), wiegand.length().div_ceil(4));
            match wiegand.formats().next() {
                Some((_, numbers)) => {
                    let [facility, number] = site(numbers);
                    all([facility, number, more(BITS, plain(wiegand.length())), more(DATA, data)])
                }
                None => door(None, wiegand.length(), data),
            }
        }
        Facts::HidProx(HidProx::Unknown(bits)) => all([main(DATA, hex(bits, 11))]),
        Facts::HidExtended(card) => all([main(DATA, hex(card.bits, 23))]),
        Facts::Pyramid(card) => all([
            main(FACILITY, padded(card.facility, 3)),
            main(NUMBER, padded(card.number, 5)),
            more(BITS, plain(26_u8)),
        ]),
        Facts::Viking(card) => all([main(NUMBER, hex(card.number, 8))]),
        Facts::Jablotron(card) => all([main(NUMBER, plain(card.number()))]),
        Facts::Paradox(card) => all([main(FACILITY, plain(card.facility)), main(NUMBER, plain(card.number))]),
        Facts::PacStanley(card) => all([main(NUMBER, hex(card.number, 8))]),
        Facts::Keri(card) => {
            let numbers = card.numbers();
            all([
                main(FACILITY, plain(numbers.facility)),
                main(NUMBER, plain(numbers.number)),
                more(INTERNAL, plain(card.id)),
            ])
        }
        Facts::Gallagher(card) => all([
            main(FACILITY, plain(card.facility)),
            main(NUMBER, plain(card.number)),
            more(REGION, plain(card.region)),
            more(ISSUE, plain(card.issue)),
        ]),
        Facts::Nexwatch(card) => {
            let kind = match card.kind {
                Some(NexwatchKind::Quadrakey) => Value::Name("Quadrakey"),
                Some(NexwatchKind::Nexkey) => Value::Name("Nexkey"),
                Some(NexwatchKind::Honeywell) => Value::Name("Honeywell"),
                None => Value::Words(UNKNOWN),
            };
            all([main(NUMBER, plain(card.number)), more(MODE, plain(card.mode)), more(KIND, kind)])
        }
        Facts::RadioKey(RadioKey::Plain { number }) => all([main(NUMBER, plain(number))]),
        Facts::RadioKey(RadioKey::Door { length, facility, number, .. }) => {
            let length: u8 = match length {
                RadioKeyLength::Bits26 => 26,
                RadioKeyLength::Bits32 => 32,
            };
            all([main(FACILITY, plain(facility)), main(NUMBER, plain(number)), more(BITS, plain(length))])
        }
        Facts::GProx2(tag) => match tag.numbers() {
            Some(numbers) => {
                let [facility, number] = site(numbers);
                all([
                    facility,
                    number,
                    more(BITS, plain(tag.length)),
                    more(PROFILE, hex(tag.profile, 4)),
                    more(KEY, plain(tag.key)),
                    more(CHECKSUM, plain(tag.check)),
                ])
            }
            None => all([main(DATA, bytes(card.data()))]),
        },
        Facts::Noralsy(fob) => {
            let century = if fob.is_before_2000() { 0x1900 } else { 0x2000 };
            all([main(NUMBER, hex(fob.digits, 7)), more(YEAR, hex(century | u32::from(fob.year), 4))])
        }
        Facts::InstaFob(fob) => all([main(NUMBER, hex(fob.number, 8)), more(MARK, hex(fob.mark, 8))]),
    }
}

/// A card with bits for a door. Where nobody knows what they mean, they are what there is to show.
fn door(numbers: Option<Numbers>, length: u8, data: Value) -> Room {
    match numbers.map(site) {
        Some([facility, number]) => all([facility, number, more(BITS, plain(length))]),
        None => all([main(DATA, data), main(BITS, plain(length))]),
    }
}

fn site(numbers: Numbers) -> [Option<Fact>; 2] {
    [numbers.facility.and_then(|facility| main(FACILITY, plain(facility))), main(NUMBER, plain(numbers.number))]
}

/// It does not compile when there are more of them than there is room for.
fn all<const COUNT: usize>(facts: [Option<Fact>; COUNT]) -> Room {
    const { assert!(COUNT <= MOST, "there is no room for that many") };
    let mut room = [None; MOST];
    room[..COUNT].copy_from_slice(&facts);
    room
}

fn main(words: Words, value: Value) -> Option<Fact> {
    Some(Fact { words, value, is_main: true })
}

fn more(words: Words, value: Value) -> Option<Fact> {
    Some(Fact { words, value, is_main: false })
}

/// One that is wrong is worth a word even where there is little room.
fn check(words: Words, is_right: bool) -> Fact {
    Fact { words, value: Value::Words(if is_right { RIGHT } else { WRONG }), is_main: !is_right }
}

fn plain(number: impl Into<u64>) -> Value {
    Value::Number(number.into(), 1)
}

fn padded(number: impl Into<u64>, digits: u8) -> Value {
    Value::Number(number.into(), digits)
}

fn hex(number: impl Into<u128>, digits: u8) -> Value {
    Value::Hex(number.into(), digits)
}

/// No card has more than twelve.
fn bytes(bytes: &[u8]) -> Value {
    hex(bytes.iter().fold(0, |all, byte| all << 8 | u128::from(*byte)), 2 * bytes.len() as u8)
}

fn yes(is: bool) -> Value {
    Value::Words(if is { YES } else { NO })
}

impl Value {
    pub fn show(self, style: Style) -> impl Display {
        Shown(self, style)
    }
}

struct Shown(Value, Style);

impl Display for Shown {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        let Self(value, style) = self;
        match *value {
            Value::Number(number, digits) => write!(f, "{number:0digits$}", digits = usize::from(digits)),
            Value::Hex(number, digits) => write!(f, "{number:0digits$X}", digits = usize::from(digits)),
            Value::Name(name) => f.write_str(name),
            Value::Words(words) => f.write_str((style.words)(words)),
            Value::Temperature(temperature) => {
                let (hundredths, unit) =
                    if style.is_metric { (temperature.celsius(), 'C') } else { (temperature.fahrenheit(), 'F') };
                // All of them are far above zero.
                let tenths = (hundredths + 5) / 10;
                write!(f, "{}{}{} °{unit}", tenths / 10, (style.words)(POINT), tenths % 10)
            }
        }
    }
}

struct Text {
    card: Card,
    style: Style,
    between: &'static str,
    is_brief: bool,
}

impl Display for Text {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        let facts = facts(&self.card).filter(|fact| fact.is_main || !self.is_brief);
        for (at, fact) in facts.enumerate() {
            let before = if at == 0 { "" } else { self.between };
            write!(f, "{before}{}: {}", (self.style.words)(fact.words), fact.value.show(self.style))?;
        }
        Ok(())
    }
}

struct Uid(Card);

impl Display for Uid {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        for (at, byte) in self.0.data().iter().enumerate() {
            write!(f, "{}{byte:02X}", if at == 0 { "" } else { " " })?;
        }
        Ok(())
    }
}
