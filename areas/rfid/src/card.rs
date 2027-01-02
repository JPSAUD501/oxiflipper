// SPDX-License-Identifier: GPL-3.0-only

//! A card as a person knows it: by the numbers that are printed on it.

use core::fmt::Write as _;

use oxiflipper_design::{Icon, Line, Text};
use oxiflipper_rfid::{Card, Facts, Format, HidProx, Jablotron, Keri, KeriNumbers, Protocol, RadioKey};
use oxiflipper_rfid_words::{self as words, Style, Value, Words};
use oxiflipper_tags::{Extra, Facts as Lines, Menu, Sort, Tag};
use oxiflipper_ui::{
    Both, Choice, Language, Stays,
    packed::{Names, Pack, packed},
};

/// The words of a card are the same for the screens and the apps, and come from one place.
const fn both(words: Words) -> Both {
    Both(words.english, words.portuguese)
}

pub(crate) const FACILITY: Both = both(words::FACILITY);
pub(crate) const NUMBER: Both = both(words::NUMBER);
pub(crate) const REGION: Both = both(words::REGION);
pub(crate) const COUNTRY: Both = both(words::COUNTRY);
pub(crate) const VERSION: Both = both(words::VERSION);
pub(crate) const ISSUE: Both = both(words::ISSUE);
pub(crate) const BYTES: Both = Both("Bytes", "Bytes");
pub(crate) const LOOKS_WRONG: Both = Both("Looks wrong", "Não confere");

fn style(language: Language) -> Style {
    let words = match language {
        Language::English => |words: Words| words.english,
        Language::Portuguese => |words: Words| words.portuguese,
    };
    Style { words, is_metric: true }
}

/// What the device has in hand: a card that was read, typed or opened.
#[derive(Clone, PartialEq, Eq, Debug, Stays)]
pub struct InHand {
    pub card: Card,
    /// The one that a blank asks for. The device gave it to one that it wrote, or the file has it.
    pub password: Option<u32>,
    /// Of the file, and none for one that is not saved.
    pub path: Option<Line>,
    /// What it says of itself. Only one without a file is known by that.
    pub(crate) title: Text<48>,
    /// From the list of countries on the SD card.
    pub country: Text<32>,
}

/// What a row of a menu does that only these cards have.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Does {
    Copy,
    CopyLocked,
    Numbers,
    LetGo,
}

const COPY: Extra<Does> = Extra { words: Both("Copy", "Copiar"), note: "", sends: false, does: Does::Copy };
const COPY_LOCKED: Extra<Does> =
    Extra { words: Both("Lock a copy", "Travar cópia"), note: "", sends: false, does: Does::CopyLocked };
const NUMBERS: Extra<Does> =
    Extra { words: Both("Edit number", "Mudar número"), note: "", sends: false, does: Does::Numbers };
/// Of one that waits to be saved.
const FORGET: Extra<Does> = Extra { words: Both("Forget it", "Esquecer"), note: "", sends: false, does: Does::LetGo };

impl InHand {
    /// One that is in no file.
    pub fn new(card: Card) -> Self {
        let title = Text::from_format(format_args!("{} {}", card.protocol().name(), sign(&card).as_str()));
        Self { card, password: None, path: None, title, country: Text::default() }
    }

    /// The one of a file, which gives it its name.
    pub fn saved(card: Card, password: Option<u32>, path: Line) -> Self {
        Self { card, password, path: Some(path), title: Text::default(), country: Text::default() }
    }

    /// The name of the file, or what the card says.
    pub fn name(&self) -> Line {
        self.path.as_ref().map_or_else(|| self.title(), |path| Line::of(stem(path.as_str())))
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
    /// The digits that it always has where people write it in base 16.
    pub hex: Option<u8>,
}

impl Number {
    pub fn shown(&self) -> Text<24> {
        match self.hex {
            Some(digits) => Text::from_format(format_args!("{:0digits$X}", self.value, digits = usize::from(digits))),
            None => Text::from_format(format_args!("{}", self.value)),
        }
    }
}

/// A card has at most four of them.
pub(crate) fn numbers(card: &Card) -> impl Iterator<Item = Number> {
    let hex = words::facts(card).find(|fact| fact.words == words::NUMBER).and_then(|fact| match fact.value {
        Value::Hex(_, digits) => Some(digits),
        _ => None,
    });
    let mut all = [None; 4];
    let mut count = 0;
    change(&mut card.facts(), &mut |words, value, most| {
        if let Some(place) = all.get_mut(count) {
            *place = Some(Number { words, value, most, hex: hex.filter(|_| words == NUMBER) });
            count += 1;
        }
        value
    });
    all.into_iter().flatten()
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
pub(crate) fn bytes(card: &Card) -> Text<48> {
    Text::from_format(format_args!("{}", words::uid(card)))
}

/// What tells this card from another one, in a few letters.
fn sign(card: &Card) -> Text<24> {
    let main = |wanted| words::facts(card).find(|fact| fact.is_main && fact.words == wanted).map(|fact| fact.value);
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
    match (main(words::FACILITY), main(words::NUMBER)) {
        (facility, Some(number)) => {
            if let Some(facility) = facility {
                brief(facility, &mut text);
                let _ = text.push('/');
            }
            brief(number, &mut text);
        }
        _ => {
            let bytes = bytes(card);
            // In a name "…" is what the screen left out.
            let _ = write!(text, "{}..", bytes.as_str().get(..8).unwrap_or(bytes.as_str()));
        }
    }
    text
}

/// The metric system is what both languages are read in.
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
        Line::of(self.title.as_str())
    }

    fn facts(&self, language: Language) -> Lines {
        let mut lines = Lines::default();
        let card = &self.card;
        if let Some(wrong) = wrong(card) {
            lines.push(LOOKS_WRONG, format_args!("{}", wrong.of(language)));
        }
        // Whoever opens this has the card in the other hand, and compares what is printed on it.
        let place = |words| match words {
            words::PRINTED => 0,
            words::PRINTED_SHORT => 1,
            words::NUMBER => 2,
            _ => 3,
        };
        for fact in (0..=3).flat_map(|at| words::facts(card).filter(move |fact| place(fact.words) == at)) {
            let (name, value) = (both(fact.words), fact.value.show(style(language)));
            match fact.value {
                // Whether it adds up is only worth a line when it does not, which is the first.
                Value::Words(_) if matches!(fact.words, words::PARITY | words::CHECKSUM) => {}
                _ if fact.words == words::COUNTRY => {
                    let country = self.country.as_str();
                    let between = if country.is_empty() { "" } else { " " };
                    lines.push(name, format_args!("{value}{between}{country}"));
                }
                _ => lines.push(name, format_args!("{value}")),
            }
        }
        lines.push(both(words::KIND), format_args!("{}", card.protocol().name()));
        if let Some(maker) = card.protocol().manufacturer() {
            lines.push(Both("Maker", "Fabricante"), format_args!("{maker}"));
        }
        lines.push(BYTES, format_args!("{}", bytes(card).as_str()));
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

    fn last_row(&self, menu: Menu) -> Option<Extra<Does>> {
        (menu == Menu::Found).then_some(FORGET)
    }
}

/// What does not add up, if anything.
pub(crate) fn wrong(card: &Card) -> Option<Both> {
    let checks = card.checks();
    if checks.checksum.is_some_and(|sum| sum.found != sum.right) {
        return Some(both(words::CHECKSUM));
    }
    (checks.parity == Some(false)).then_some(both(words::PARITY))
}

/// The type of a card that is typed in.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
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

    const KEYS: Names = {
        const fn write<const ROOM: usize>(kind: &Kind, to: &mut Pack<ROOM>) {
            to.text(kind.0.name());
        }
        Names::of(packed!(write, Kind::ALL))
    };

    const WORDS: &'static [Both] = &{
        let mut words = [Both("", ""); Self::ALL.len()];
        let mut at = 0;
        while at < words.len() {
            let name = Self::ALL[at].0.name();
            words[at] = Both(name, name);
            at += 1;
        }
        words
    };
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
