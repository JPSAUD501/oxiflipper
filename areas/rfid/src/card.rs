// SPDX-License-Identifier: GPL-3.0-only

//! A card as a person knows it: by the numbers that are printed on it.

use core::fmt::Write as _;

use oxiflipper_design::{Icon, Line, Text};
use oxiflipper_protocol::oxi::{RfidKindsResultKind, RfidKindsResultNumber};
use oxiflipper_rfid::{Card, Facts, Format, HidProx, Jablotron, Keri, KeriNumbers, Protocol, RadioKey};
use oxiflipper_rfid_words::{self as rfid_words, Style, Value, Words};
use oxiflipper_tags::{Extra, Facts as Lines, Menu, Sort, Tag};
use oxiflipper_ui::{Both, Choice, Language};

use crate::screen::KindsPage;

/// The words of a card are the same for the screens and the apps, and come from one place.
const fn both(words: Words) -> Both {
    Both(words.english, words.portuguese)
}

const FACILITY: Both = both(rfid_words::FACILITY);
const NUMBER: Both = both(rfid_words::NUMBER);
const REGION: Both = both(rfid_words::REGION);
const COUNTRY: Both = both(rfid_words::COUNTRY);
const VERSION: Both = both(rfid_words::VERSION);
const ISSUE: Both = both(rfid_words::ISSUE);
pub(crate) const BYTES: Both = Both("Bytes", "Bytes");
pub(crate) const LOOKS_WRONG: Both = Both("Looks wrong", "Não confere");

/// What the device has in hand: a card that was read, typed or opened.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct InHand {
    pub card: Card,
    /// The one that a blank asks for. The device gave it to one that it wrote, or the file has it.
    pub password: Option<u32>,
    /// Of the file, and none for one that is not saved.
    pub path: Option<Line>,
    /// From the list of countries on the SD card.
    pub country: Text<32>,
}

/// What a row of a menu does that only these cards have.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Does {
    Copy,
    CopyLocked,
    Numbers,
}

const COPY: Extra<Does> = Extra { words: Both("Copy", "Copiar"), note: "", sends: false, does: Does::Copy };
/// Only this blank can have a password.
const COPY_LOCKED: Extra<Does> =
    Extra { words: Both("Copy locked", "Cópia travada"), note: "T5577", sends: false, does: Does::CopyLocked };
const NUMBERS: Extra<Does> = Extra { words: Both("Numbers", "Números"), note: "", sends: false, does: Does::Numbers };

impl InHand {
    pub fn new(card: Card) -> Self {
        Self { card, password: None, path: None, country: Text::default() }
    }

    /// The name of the file, or what the card says.
    pub fn name(&self) -> Line {
        match &self.path {
            Some(path) => Line::of(stem(path.as_str())),
            None => self.title(),
        }
    }

    /// Whether a blank has a place for a password beside what this card says.
    pub fn can_lock(&self) -> bool {
        self.card.t5577().is_some_and(|image| image.write(None, Some(1)).is_some())
    }

    /// The code of the country of an animal, which the list on the SD card has a name for.
    pub fn country_code(&self) -> Option<u16> {
        match self.card.facts() {
            Facts::FdxB(chip) => Some(chip.country),
            _ => None,
        }
    }
}

/// The name of a file without its folder and its ending.
pub(crate) fn stem(path: &str) -> &str {
    let name = path.rsplit_once('/').map_or(path, |(_, name)| name);
    [".rfid", ".ask.raw", ".psk.raw"].iter().find_map(|end| name.strip_suffix(end)).unwrap_or(name)
}

pub(crate) fn folder(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(folder, _)| folder)
}

/// Goes through the numbers of a card that a person can type, with the most that each can be, and puts back what it is
/// given for each of them.
fn change(facts: &mut Facts, see: &mut dyn FnMut(Both, u64, u64) -> u64) {
    let mut small = |words, number: &mut u8, most: u8| *number = see(words, (*number).into(), most.into()) as u8;
    match facts {
        Facts::Em4100(_, card) | Facts::Electra(card, _) => {
            small(FACILITY, &mut card.facility, u8::MAX);
            card.number = see(NUMBER, card.number.into(), u16::MAX.into()) as u16;
        }
        Facts::H10301(card) => {
            small(FACILITY, &mut card.facility, u8::MAX);
            card.number = see(NUMBER, card.number.into(), u16::MAX.into()) as u16;
        }
        Facts::Indala26(card) => {
            small(FACILITY, &mut card.facility, u8::MAX);
            card.number = see(NUMBER, card.number.into(), u16::MAX.into()) as u16;
        }
        Facts::IoProx(card) => {
            small(FACILITY, &mut card.facility, u8::MAX);
            small(VERSION, &mut card.version, u8::MAX);
            card.number = see(NUMBER, card.number.into(), u16::MAX.into()) as u16;
        }
        Facts::Pyramid(card) => {
            small(FACILITY, &mut card.facility, u8::MAX);
            card.number = see(NUMBER, card.number.into(), u16::MAX.into()) as u16;
        }
        Facts::Paradox(card) => {
            small(FACILITY, &mut card.facility, u8::MAX);
            card.number = see(NUMBER, card.number.into(), u16::MAX.into()) as u16;
        }
        Facts::Keri(card) => {
            let KeriNumbers { mut facility, number } = card.numbers();
            small(FACILITY, &mut facility, 0x1F);
            let number = see(NUMBER, number.into(), 0x3F_FFFF) as u32;
            let new = KeriNumbers { facility, number };
            // Some of its bits are in no number, and are left as they are when nothing changes.
            if new != card.numbers()
                && let Some(new) = Keri::of(new)
            {
                *card = new;
            }
        }
        Facts::Gallagher(card) => {
            small(REGION, &mut card.region, 0xF);
            card.facility = see(FACILITY, card.facility.into(), 0xFFFF) as u32;
            card.number = see(NUMBER, card.number.into(), 0xFF_FFFF) as u32;
            card.issue = see(ISSUE, card.issue.into(), 0xF) as u8;
        }
        Facts::FdxB(chip) => {
            chip.country = see(COUNTRY, chip.country.into(), 0x3FF) as u16;
            chip.national = see(NUMBER, chip.national, (1 << 38) - 1);
        }
        Facts::Jablotron(card) => {
            let old = card.number();
            let new = see(NUMBER, old, 9_999_999_999);
            if new != old {
                *card = Jablotron { digits: (0..10).fold(0, |all, at| all | ((new / 10u64.pow(at) % 10) << (4 * at))) };
            }
        }
        Facts::Viking(card) => card.number = see(NUMBER, card.number.into(), u32::MAX.into()) as u32,
        Facts::PacStanley(card) => card.number = see(NUMBER, card.number.into(), u32::MAX.into()) as u32,
        Facts::Idteck(card) => card.number = see(NUMBER, card.number.into(), u32::MAX.into()) as u32,
        Facts::InstaFob(card) => card.number = see(NUMBER, card.number.into(), u32::MAX.into()) as u32,
        Facts::Nexwatch(card) => card.number = see(NUMBER, card.number.into(), u32::MAX.into()) as u32,
        Facts::RadioKey(RadioKey::Plain { number }) => {
            *number = see(NUMBER, (*number).into(), u32::MAX.into()) as u32;
        }
        Facts::HidProx(HidProx::Known(wiegand)) => {
            let Some((format, mut numbers)) = wiegand.formats().next() else { return };
            let (site, most) = match format {
                Format::H10301 => (u8::MAX.into(), u16::MAX.into()),
                Format::H10306 => (u16::MAX.into(), u16::MAX.into()),
                Format::Corporate1000 => (0xFFF, 0xF_FFFF),
                Format::H10304 => (u16::MAX.into(), 0x7_FFFF),
                Format::H10302 => (0, (1 << 35) - 1),
            };
            numbers.facility = numbers.facility.map(|facility| see(FACILITY, facility.into(), site) as u32);
            numbers.number = see(NUMBER, numbers.number, most);
            if let Some(new) = format.write(numbers) {
                *wiegand = new;
            }
        }
        // How the others keep a check of their numbers is not known, so only their bytes can be typed.
        Facts::Awid(_)
        | Facts::FdxA(_)
        | Facts::HidProx(HidProx::Unknown(_))
        | Facts::HidExtended(_)
        | Facts::RadioKey(RadioKey::Door { .. })
        | Facts::GProx2(_)
        | Facts::Noralsy(_) => {}
    }
}

/// One of the numbers that a person can type.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Number {
    pub words: Both,
    pub value: u64,
    pub most: u64,
    /// These cards have it on them in base 16.
    pub is_hex: bool,
}

impl Number {
    pub fn text(self) -> Text<24> {
        match self.is_hex {
            true => Text::from_format(format_args!("{:08X}", self.value)),
            false => Text::from_format(format_args!("{}", self.value)),
        }
    }
}

/// A card has at most four of them.
pub(crate) fn numbers(card: &Card) -> impl Iterator<Item = Number> {
    let mut all = [None; 4];
    let mut count = 0;
    let is_hex =
        matches!(card.facts(), Facts::Viking(_) | Facts::PacStanley(_) | Facts::Idteck(_) | Facts::InstaFob(_));
    change(&mut card.facts(), &mut |words, value, most| {
        if let Some(place) = all.get_mut(count) {
            *place = Some(Number { words, value, most, is_hex });
            count += 1;
        }
        value
    });
    all.into_iter().flatten()
}

/// One page of the table of card kinds, for a program, from the kind at `from`. The numbers of each kind come from the
/// same [`numbers`] layout as the screens, so there is no second table to drift from it.
pub(crate) fn kinds_page(from: u32) -> KindsPage {
    let nothing = RfidKindsResultNumber { name: "", most: 0, most_high: 0 };
    let empty = RfidKindsResultKind { name: "", maker: "", bytes: 0, numbers: 0 };
    let mut page = KindsPage {
        from,
        total: Kind::ALL.len() as u32,
        kinds: [empty; KindsPage::KINDS],
        kinds_len: 0,
        numbers: [nothing; KindsPage::NUMBERS],
        numbers_len: 0,
        done: false,
    };
    let rest = Kind::ALL.get(from as usize..).unwrap_or_default();
    for Kind(protocol) in rest.iter().take(KindsPage::KINDS) {
        let mut count = 0;
        if let Some(card) = Kind(*protocol).blank() {
            for number in numbers(&card) {
                let Some(slot) = page.numbers.get_mut(page.numbers_len) else { break };
                *slot = RfidKindsResultNumber {
                    name: number.words.0,
                    most: number.most as u32,
                    most_high: (number.most >> 32) as u32,
                };
                page.numbers_len += 1;
                count += 1;
            }
        }
        page.kinds[page.kinds_len] = RfidKindsResultKind {
            name: protocol.name(),
            maker: protocol.manufacturer().unwrap_or(""),
            bytes: protocol.size() as u32,
            numbers: count,
        };
        page.kinds_len += 1;
    }
    page
}

/// The card with another one of its [`numbers`]. Its parities and sums follow.
pub(crate) fn with_number(card: &Card, at: usize, number: u64) -> Option<Card> {
    let mut facts = card.facts();
    let mut count = 0;
    let mut fits = false;
    change(&mut facts, &mut |_, value, most| {
        let is_it = count == at && number <= most;
        fits |= is_it;
        count += 1;
        if is_it { number } else { value }
    });
    Card::of(&facts).filter(|_| fits)
}

/// "01 2F 7A".
pub(crate) fn hex(bytes: &[u8]) -> Text<48> {
    let mut text = Text::default();
    for (at, byte) in bytes.iter().enumerate() {
        let _ = write!(text, "{}{byte:02X}", if at == 0 { "" } else { " " });
    }
    text
}

/// What tells this card from another one, in a few letters.
fn sign(card: &Card) -> Text<24> {
    let main = |words| rfid_words::facts(card).find(|fact| fact.is_main && fact.words == words).map(|fact| fact.value);
    let brief = |value, to: &mut Text<24>| {
        let _ = match value {
            Value::Number(number, _) => write!(to, "{number}"),
            value => write!(to, "{}", value.show(style(Language::English))),
        };
    };
    let mut text = Text::default();
    if let Facts::FdxB(chip) = card.facts() {
        return Text::from_format(format_args!("{:03} {:012}", chip.country, chip.national));
    }
    match (main(rfid_words::FACILITY), main(rfid_words::NUMBER)) {
        (facility, Some(number)) => {
            if let Some(facility) = facility {
                brief(facility, &mut text);
                let _ = text.push('/');
            }
            brief(number, &mut text);
        }
        _ => {
            let start = card.data().get(..3).unwrap_or_default();
            let _ = write!(text, "{}…", hex(start).as_str());
        }
    }
    text
}

/// The metric system is what both languages are read in.
fn style(language: Language) -> Style {
    let words = match language {
        Language::English => |words: Words| words.english,
        Language::Portuguese => |words: Words| words.portuguese,
    };
    Style { words, is_metric: true }
}

impl Tag for InHand {
    type Does = Does;

    const SORT: Sort = Sort::Card;

    fn icon(&self) -> Icon {
        Icon::Card
    }

    /// No file can have a "/" in its name.
    fn kind(&self) -> Line {
        let mut kind = Line::default();
        self.card.protocol().name().chars().for_each(|letter| _ = kind.push(if letter == '/' { '-' } else { letter }));
        kind
    }

    fn title(&self) -> Line {
        Line::from_format(format_args!("{} {}", self.card.protocol().name(), sign(&self.card).as_str()))
    }

    fn facts(&self, language: Language) -> Lines {
        let mut lines = Lines::default();
        let card = &self.card;
        lines.push(Both("Type", "Tipo"), format_args!("{}", card.protocol().name()));
        if let Some(maker) = card.protocol().manufacturer() {
            lines.push(Both("Maker", "Fabricante"), format_args!("{maker}"));
        }
        for fact in rfid_words::facts(card) {
            let (words, value) = (both(fact.words), fact.value.show(style(language)));
            match self.country.as_str() {
                name if words == COUNTRY && !name.is_empty() => lines.push(words, format_args!("{value} {name}")),
                _ => lines.push(words, format_args!("{value}")),
            }
        }
        lines.push(BYTES, format_args!("{}", hex(card.data()).as_str()));
        if let Some(password) = self.password {
            lines.push(Both("Password", "Senha"), format_args!("{password:08X}"));
        }
        lines
    }

    fn rows(&self, menu: Menu) -> &'static [Extra<Does>] {
        match (menu, self.can_lock()) {
            (Menu::Found, true) => &[COPY, COPY_LOCKED],
            (Menu::Found, false) => &[COPY],
            (_, true) => &[COPY, COPY_LOCKED, NUMBERS],
            (_, false) => &[COPY, NUMBERS],
        }
    }
}

/// What does not add up, if anything.
pub(crate) fn wrong(card: &Card) -> Option<Both> {
    let checks = card.checks();
    if checks.checksum.is_some_and(|sum| sum.found != sum.right) {
        return Some(both(rfid_words::CHECKSUM));
    }
    (checks.parity == Some(false)).then_some(both(rfid_words::PARITY))
}

/// The type of a card that is typed in.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Kind(pub Protocol);

impl Choice for Kind {
    /// The six that people have, and then the others by the alphabet.
    const ALL: &'static [Self] = &[
        Self(Protocol::Em4100),
        Self(Protocol::H10301),
        Self(Protocol::Indala26),
        Self(Protocol::IoProx),
        Self(Protocol::Awid),
        Self(Protocol::FdxB),
        Self(Protocol::Em4100Rf16),
        Self(Protocol::Em4100Rf32),
        Self(Protocol::Electra),
        Self(Protocol::FdxA),
        Self(Protocol::Gallagher),
        Self(Protocol::GProx2),
        Self(Protocol::HidExtended),
        Self(Protocol::HidProx),
        Self(Protocol::Idteck),
        Self(Protocol::InstaFob),
        Self(Protocol::Jablotron),
        Self(Protocol::Keri),
        Self(Protocol::Nexwatch),
        Self(Protocol::Noralsy),
        Self(Protocol::PacStanley),
        Self(Protocol::Paradox),
        Self(Protocol::Pyramid),
        Self(Protocol::RadioKey),
        Self(Protocol::Viking),
    ];

    fn key(self) -> &'static str {
        self.0.name()
    }

    fn words(self) -> Both {
        Both(self.0.name(), self.0.name())
    }
}

impl Kind {
    /// A card with nothing typed yet. It is one that its type can have, so what has a mark of its own has it already.
    pub fn blank(self) -> Option<Card> {
        const NOTHING: [u8; 12] = [0; 12];
        let empty = Card::new(self.0, NOTHING.get(..self.0.size())?)?;
        let facts = match empty.facts() {
            Facts::Idteck(card) => {
                Facts::Idteck(oxiflipper_rfid::Idteck { mark: oxiflipper_rfid::Idteck::MARK, ..card })
            }
            Facts::InstaFob(card) => {
                Facts::InstaFob(oxiflipper_rfid::InstaFob { mark: oxiflipper_rfid::InstaFob::MARK, ..card })
            }
            Facts::Electra(card, _) => Facts::Electra(card, oxiflipper_rfid::ELECTRA_ENDINGS[0]),
            Facts::Nexwatch(card) => {
                let kind = Some(oxiflipper_rfid::NexwatchKind::Quadrakey);
                Facts::Nexwatch(oxiflipper_rfid::Nexwatch { mode: 1, kind, ..card })
            }
            Facts::HidProx(_) => {
                let numbers = oxiflipper_rfid::Numbers { facility: Some(0), number: 0 };
                Facts::HidProx(HidProx::Known(Format::H10301.write(numbers)?))
            }
            facts => facts,
        };
        Some(Card::of(&facts).unwrap_or(empty))
    }
}
