// SPDX-License-Identifier: GPL-3.0-only

//! A card as a person knows it: by the name that is printed on it or that it is sold by, and by its number.

use core::fmt::{self, Write as _};

use oxiflipper_desfire::Generation;
use oxiflipper_design::{Icon, Line, Text};
use oxiflipper_felica::Family;
use oxiflipper_tags::{Extra, Facts, Menu, Sort, Tag};
use oxiflipper_type4::Chip;
use oxiflipper_ui::{Both, Language, Stays};
use oxiflipper_ultralight::Model;

use crate::{
    CHANGES, ENDING,
    facts::{Fact, Style, What},
    file_name, is_draft,
    known::Known,
};

const CARD: Both = Both("Card", "Cartão");
const TYPE: Both = Both("Type", "Tipo");
const MAKER: Both = Both("Maker", "Fabricante");
const CHANGED: Both = Both("Changed", "Alterado");
const READ: Both = Both("Read", "Lido");
pub(crate) const UID: Both = Both("UID", "UID");
pub(crate) const YES: Both = Both("Yes", "Sim");
pub(crate) const NO: Both = Both("No", "Não");

/// What a card is, as far as somebody who holds it cares.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Kind {
    /// It has a name here and nothing more: this version cannot read it.
    Classic(Classic),
    Plus(Plus),
    Ultralight {
        model: Model,
        /// The kind of an Ultralight EV1 with an H in its name, for small antennas.
        is_large: bool,
    },
    Ntag4xx(Chip),
    Desfire {
        generation: Option<Generation>,
        /// In KB. 0 when the card does not say.
        size: u8,
    },
    Slix(oxiflipper_slix::Model),
    Felica(Felica),
    St25tb(oxiflipper_st25tb::Model),
    Type4,
    Bank,
    /// One of a standard, and nobody knows more.
    A {
        has_blocks: bool,
    },
    B {
        has_blocks: bool,
    },
    V,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Classic {
    Mini,
    K1,
    K2,
    K4,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Plus {
    Unknown,
    S,
    X,
    Se,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Felica {
    Standard,
    Lite,
    LiteS,
}

/// How much of it a reader gets when the device is this card.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Acts {
    Whole,
    Number,
    Never,
}

impl Kind {
    pub const fn acts(self) -> Acts {
        match self {
            Self::Ultralight { .. } | Self::Slix(_) | Self::Felica(_) | Self::Type4 | Self::V => Acts::Whole,
            Self::A { .. } | Self::Plus(_) | Self::Desfire { .. } | Self::Ntag4xx(_) => Acts::Number,
            Self::B { .. } | Self::St25tb(_) | Self::Bank | Self::Classic(_) => Acts::Never,
        }
    }

    /// Whether another tag of the same kind takes what this one has.
    pub const fn can_copy(self) -> bool {
        matches!(self, Self::Ultralight { .. } | Self::Type4)
    }

    /// Whether the person can give it another number.
    pub const fn has_numbers(self) -> bool {
        !matches!(self.acts(), Acts::Never)
    }

    /// Whether this version can do more with it than say what it is.
    pub const fn is_supported(self) -> bool {
        !matches!(self, Self::Classic(_))
    }

    /// Whether such a card can have this number.
    pub fn takes(self, uid: &Uid) -> bool {
        match self {
            // Every number of this standard begins with it.
            Self::V => uid.bytes().first() == Some(&0xE0),
            // Its number says which SLIX it is, and the rest of the file is of that one.
            Self::Slix(model) => uid.bytes().try_into().ok().and_then(oxiflipper_slix::Model::of) == Some(model),
            _ => true,
        }
    }

    /// The name that is printed or sold, the same in both languages but for four of them.
    pub fn name(self, language: Language) -> Text<24> {
        let both = |Both(english, portuguese)| match language {
            Language::English => english,
            Language::Portuguese => portuguese,
        };
        let name = match self {
            Self::Classic(size) => match size {
                Classic::Mini => "Classic Mini",
                Classic::K1 => "Classic 1K",
                Classic::K2 => "Classic 2K",
                Classic::K4 => "Classic 4K",
            },
            Self::Plus(plus) => match plus {
                Plus::Unknown => "Plus",
                Plus::S => "Plus S",
                Plus::X => "Plus X",
                Plus::Se => "Plus SE",
            },
            Self::Ultralight { model, is_large } => label(model, is_large),
            Self::Ntag4xx(chip) => match chip {
                Chip::Ntag413 => "NTAG413 DNA",
                Chip::Ntag424 => "NTAG424 DNA",
                Chip::Ntag424Tamper => "NTAG424 DNA TT",
                Chip::OtherNtag4xx | Chip::Desfire | Chip::Other => "NTAG 4xx",
            },
            Self::Desfire { generation, size } => {
                let generation = match generation {
                    Some(Generation::Ev1) => " EV1",
                    Some(Generation::Ev2) => " EV2",
                    Some(Generation::Ev2Xl) => " EV2 XL",
                    Some(Generation::Ev3) => " EV3",
                    Some(Generation::Duox) => " Duox",
                    Some(Generation::First) | None => "",
                };
                return match size {
                    0 => Text::from_format(format_args!("DESFire{generation}")),
                    size => Text::from_format(format_args!("DESFire{generation} {size}K")),
                };
            }
            Self::Slix(model) => model.name(),
            Self::Felica(felica) => match felica {
                Felica::Standard => "FeliCa",
                Felica::Lite => "FeliCa Lite",
                Felica::LiteS => "FeliCa Lite-S",
            },
            Self::St25tb(model) => model.chip(),
            Self::Type4 => "Type 4",
            Self::Bank => both(Both("Bank card", "Cartão de banco")),
            Self::A { .. } => both(Both("NFC-A card", "Cartão NFC-A")),
            Self::B { .. } => both(Both("NFC-B card", "Cartão NFC-B")),
            Self::V => both(Both("NFC-V tag", "Tag NFC-V")),
        };
        Text::of(name)
    }

    /// Shorter, for the name of a file. A person changes it anyway.
    fn short(self, language: Language) -> Text<24> {
        match self {
            Self::Desfire { .. } => Text::of("DESFire"),
            Self::Plus(_) => Text::of("Plus"),
            Self::Felica(_) => Text::of("FeliCa"),
            Self::A { .. } | Self::B { .. } | Self::V => Text::of("NFC"),
            Self::St25tb(_) => Text::of("ST25TB"),
            kind => kind.name(language),
        }
    }
}

const fn label(model: Model, is_large: bool) -> &'static str {
    match (model, is_large) {
        (Model::Ultralight, _) => "Ultralight",
        (Model::UltralightC, _) => "Ultralight C",
        (Model::Ultralight11, false) => "Ultralight 11",
        (Model::Ultralight11, true) => "Ultralight H11",
        (Model::Ultralight21, false) => "Ultralight 21",
        (Model::Ultralight21, true) => "Ultralight H21",
        (Model::Ntag203, _) => "NTAG203",
        (Model::Ntag213, _) => "NTAG213",
        (Model::Ntag215, _) => "NTAG215",
        (Model::Ntag216, _) => "NTAG216",
        (Model::NtagI2c1k, _) => "NTAG I2C 1K",
        (Model::NtagI2c2k, _) => "NTAG I2C 2K",
        (Model::NtagI2cPlus1k, _) => "NTAG I2C+ 1K",
        (Model::NtagI2cPlus2k, _) => "NTAG I2C+ 2K",
    }
}

impl Felica {
    pub const fn of(family: Option<Family>) -> Self {
        match family {
            Some(Family::Lite | Family::LinkAsLite) => Self::Lite,
            Some(Family::LiteS) => Self::LiteS,
            _ => Self::Standard,
        }
    }
}

/// The number of a card, whatever its kind.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug, Stays)]
pub struct Uid {
    bytes: [u8; 10],
    length: u8,
}

impl Uid {
    /// As much of it as there is room for. No card has more.
    pub fn new(bytes: &[u8]) -> Self {
        let mut uid = Self::default();
        for (place, byte) in uid.bytes.iter_mut().zip(bytes) {
            *place = *byte;
            uid.length += 1;
        }
        uid
    }

    pub fn bytes(&self) -> &[u8] {
        &self.bytes[..self.length.into()]
    }

    /// "04 A1..3E", for a line that has room for little. "…" is only for what the display itself leaves out: a name cannot
    /// have it.
    pub fn short(&self) -> Text<16> {
        match self.bytes() {
            [first, second, .., last] if self.length > 4 => {
                Text::from_format(format_args!("{first:02X} {second:02X}..{last:02X}"))
            }
            bytes => Text::from_format(format_args!("{}", Hex(bytes))),
        }
    }
}

/// Bytes as people write them: "04 A1 7C".
pub struct Hex<'a>(pub &'a [u8]);

impl fmt::Display for Hex<'_> {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (at, byte) in self.0.iter().enumerate() {
            if at > 0 {
                out.write_char(' ')?;
            }
            write!(out, "{byte:02X}")?;
        }
        Ok(())
    }
}

/// What a card has beside its number, so that a menu has no row that leads to nothing.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug, Stays)]
pub struct Has {
    pub contents: bool,
    pub secrets: Secrets,
    /// Whether the emulated tag takes any password. None for a kind that does not know such a thing.
    pub takes_any: Option<bool>,
    /// Whether there is a way to open what is still closed.
    pub is_locked: bool,
}

/// What the row of the secrets is called.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug, Stays)]
pub enum Secrets {
    #[default]
    None,
    Keys,
    Passwords,
}

/// Why a part of a card is not here, when that part cannot be counted or has no room.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug, Stays)]
pub enum Lacks {
    #[default]
    Nothing,
    /// The device has no room for it, and reading the card again changes nothing.
    Room,
    /// It was not read.
    Rest,
}

/// The first parts of a card that nobody could read.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Stays)]
pub struct Unread {
    parts: [u16; Self::MOST],
    count: u8,
}

impl Unread {
    pub const MOST: usize = 8;

    pub fn of(parts: impl Iterator<Item = u16>) -> Self {
        let mut unread = Self::default();
        for (place, part) in unread.parts.iter_mut().zip(parts) {
            *place = part;
            unread.count += 1;
        }
        unread
    }

    pub fn iter(&self) -> impl Iterator<Item = u16> {
        self.parts.into_iter().take(self.count.into())
    }
}

/// What the device has in hand. The memory of the card is with the work, and this is what the screens say of it.
/// `Names` is what people call it, which a work finds out after it told of the card.
#[derive(Clone, PartialEq, Eq, Debug, Stays)]
pub struct InHand<Names = Known> {
    pub kind: Kind,
    pub uid: Uid,
    /// What a card of type A says before its number, in the order in which it says it.
    pub answers: Option<([u8; 2], u8)>,
    /// How many parts were read, of how many. Both are 0 for a kind with nothing to count.
    pub read: u16,
    pub total: u16,
    pub lacks: Lacks,
    pub unread: Unread,
    /// Back ended the reading, so it can go on from there.
    pub was_stopped: bool,
    /// A reader wrote to it, or the person changed its number, and the old one is still there.
    pub is_changed: bool,
    /// Its file does not have the last change.
    pub is_unkept: bool,
    pub has: Has,
    pub known: Names,
    /// As it is written when it has a name.
    pub title: Option<Line>,
    /// How many bytes it has, as far as this version reads them.
    pub memory: u32,
    /// Of the file, and none for one that is not saved.
    pub path: Option<Line>,
    /// Another number whenever the file says something else. 0 is for one that is not saved.
    pub revision: u32,
}

/// The second row of what was found, which is what a person most likely wants of this card.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Second {
    Use,
    Details,
    GoOn,
    Rest,
}

/// A row of what was found.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Find {
    Save,
    Second(Second),
    More,
}

/// What a row of a menu does that only these cards have.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Does {
    Use,
    Rest,
    Copy,
    Numbers,
    Inside,
}

const fn row(words: Both, does: Does) -> Extra<Does> {
    Extra { words, note: "", sends: matches!(does, Does::Use), does }
}

const USE: Extra<Does> = row(Both("Use", "Usar"), Does::Use);
const REST: Extra<Does> = row(Both("Read all", "Ler o resto"), Does::Rest);
const COPY: Extra<Does> = row(Both("Copy", "Copiar"), Does::Copy);
const NUMBERS: Extra<Does> = row(Both("Edit number", "Mudar número"), Does::Numbers);
const INSIDE: Extra<Does> = row(Both("Advanced", "Avançado"), Does::Inside);

/// The rows that a card can have in a menu. One that can be copied also has numbers.
const fn rows(has_use: bool, has_rest: bool, can_copy: bool, has_numbers: bool) -> &'static [Extra<Does>] {
    match (has_use, has_rest, can_copy, has_numbers) {
        (true, true, true, _) => &[USE, REST, COPY, NUMBERS, INSIDE],
        (true, true, false, true) => &[USE, REST, NUMBERS, INSIDE],
        (true, true, false, false) => &[USE, REST, INSIDE],
        (true, false, true, _) => &[USE, COPY, NUMBERS, INSIDE],
        (true, false, false, true) => &[USE, NUMBERS, INSIDE],
        (true, false, false, false) => &[USE, INSIDE],
        (false, true, true, _) => &[REST, COPY, NUMBERS, INSIDE],
        (false, true, false, true) => &[REST, NUMBERS, INSIDE],
        (false, true, false, false) => &[REST, INSIDE],
        (false, false, true, _) => &[COPY, NUMBERS, INSIDE],
        (false, false, false, true) => &[NUMBERS, INSIDE],
        (false, false, false, false) => &[INSIDE],
    }
}

/// One of which nobody looked for the name yet.
pub type Unnamed = InHand<()>;

impl Unnamed {
    pub fn unnamed(kind: Kind, uid: Uid) -> Self {
        Self::with(kind, uid, ())
    }

    pub(crate) fn named(self, known: Known, title: Option<Line>) -> InHand {
        let Self { kind, uid, answers, read, total, lacks, unread, was_stopped, is_changed, is_unkept, has, .. } = self;
        let Self { memory, path, revision, .. } = self;
        InHand {
            kind,
            uid,
            answers,
            read,
            total,
            lacks,
            unread,
            was_stopped,
            is_changed,
            is_unkept,
            has,
            known,
            title,
            memory,
            path,
            revision,
        }
    }
}

impl<Names> InHand<Names> {
    fn with(kind: Kind, uid: Uid, known: Names) -> Self {
        Self {
            kind,
            uid,
            answers: None,
            read: 0,
            total: 0,
            lacks: Lacks::Nothing,
            unread: Unread::default(),
            was_stopped: false,
            is_changed: false,
            is_unkept: false,
            has: Has::default(),
            known,
            title: None,
            memory: 0,
            path: None,
            revision: 0,
        }
    }

    /// Whether something of it is nowhere but here.
    pub const fn is_unsaved(&self) -> bool {
        self.path.is_none() || self.is_unkept
    }

    pub const fn is_whole(&self) -> bool {
        self.read >= self.total && matches!(self.lacks, Lacks::Nothing)
    }

    /// The number of who made the chip, when the card says it.
    pub(crate) fn maker_code(&self) -> Option<u8> {
        match (self.kind, self.uid.bytes()) {
            (Kind::V | Kind::Slix(_), [_, maker, ..]) => Some(*maker),
            (Kind::St25tb(_), _) => Some(0x02),
            // A number of four bytes says nothing, and that of FeliCa is not one of these.
            (Kind::Felica(_) | Kind::B { .. } | Kind::Bank, _) => None,
            (_, [maker, _, _, _, _, ..]) => Some(*maker),
            _ => None,
        }
    }
}

impl InHand {
    pub fn new(kind: Kind, uid: Uid) -> Self {
        Self::with(kind, uid, Known::default())
    }

    pub fn second(&self) -> Second {
        match self.kind.acts() {
            _ if !self.is_whole() && self.was_stopped && self.lacks != Lacks::Room => Second::GoOn,
            _ if !self.is_whole() && self.has.is_locked => Second::Rest,
            // What a card says is what a person reads it for, when somebody knows it.
            Acts::Whole | Acts::Number if self.known.name.is_none() => Second::Use,
            _ => Second::Details,
        }
    }

    /// The rows of what was found.
    pub fn finds(&self) -> [Find; 3] {
        match self.second() {
            // Such a card is no use to anybody in the device, so to see what it says comes before to keep it.
            Second::Details => [Find::Second(Second::Details), Find::Save, Find::More],
            second => [Find::Save, Find::Second(second), Find::More],
        }
    }

    /// The one that is selected at first. It is what the card lacks, for as long as there is a way to it.
    pub fn first_find(&self) -> usize {
        usize::from(matches!(self.second(), Second::GoOn | Second::Rest))
    }

    /// The name of the file, or what the card says.
    pub fn name(&self, style: Style) -> Line {
        match &self.path {
            Some(path) if !is_draft(path) => Line::of(stem(path.as_str())),
            _ => self.title(style),
        }
    }

    /// The same with all of its number.
    pub fn whole_name(&self, style: Style) -> Line {
        match &self.path {
            Some(path) => Line::of(stem(path.as_str())),
            None => self.titled(style, format_args!("{}", Hex(self.uid.bytes()))),
        }
    }

    /// With as much of its number as tells it from another card in the hand.
    pub fn title(&self, style: Style) -> Line {
        self.titled(style, format_args!("{}", self.uid.short().as_str()))
    }

    fn titled(&self, style: Style, number: fmt::Arguments<'_>) -> Line {
        if let Some(title) = &self.title {
            return title.clone();
        }
        let kind = self.kind.name(style.language);
        // The number of a bank card is private, and what it says before is made up each time.
        match self.kind {
            Kind::Bank => Line::of(kind.as_str()),
            _ => Line::from_format(format_args!("{} {number}", kind.as_str())),
        }
    }

    /// Its name with what it is, for the question whether it may go.
    pub fn full_name(&self, style: Style) -> Line {
        let (name, kind) = (self.name(style), self.kind.name(style.language));
        match self.kind {
            Kind::Bank => Line::from_format(format_args!("{}, {}", name.as_str(), kind.as_str())),
            _ => Line::from_format(format_args!("{}, {} {}", name.as_str(), kind.as_str(), Hex(self.uid.bytes()))),
        }
    }

    pub fn kind_of_file(&self, language: Language) -> Text<24> {
        match &self.known.name {
            // Where many cards share a number there are many names, and one of them is enough here.
            Some(name) => {
                let name = name.of(language);
                let end = name.as_bytes().windows(3).position(|between| between == b" / ").unwrap_or(name.len());
                Text::of(file_name(&name[..end]).as_str())
            }
            None => self.kind.short(language),
        }
    }

    /// What there is to say of it, in the order in which a person wants it.
    pub fn details(&self, style: Style) -> Facts {
        let language = style.language;
        let mut facts = Facts::default();
        // What is left on it is what the person came for.
        let is_urgent = |what| matches!(what, What::Balance | What::TripsLeft | What::LastUse);
        let add_known = |facts: &mut Facts, urgent| {
            for Fact { what, value } in self.known.facts().filter(|fact| is_urgent(fact.what) == urgent) {
                facts.push(what.words(), format_args!("{}", value.say(style)));
            }
        };
        add_known(&mut facts, true);
        if let Some(name) = self.known.name.as_ref().map(|name| name.of(language)) {
            // The title may say it already.
            if !self.name(style).as_str().starts_with(name) {
                facts.push(CARD, format_args!("{name}"));
            }
            add_known(&mut facts, false);
        }
        facts.push(TYPE, format_args!("{}", self.kind.name(language).as_str()));
        if self.known.name.is_none() {
            add_known(&mut facts, false);
        }
        if self.is_changed {
            facts.push(CHANGED, format_args!("{}", YES.of(language)));
        }
        if !self.is_whole() && self.total > 0 {
            match language {
                Language::English => facts.push(READ, format_args!("{} of {} parts", self.read, self.total)),
                Language::Portuguese => facts.push(READ, format_args!("{} de {} partes", self.read, self.total)),
            }
        }
        if let Some(maker) = self.maker() {
            facts.push(MAKER, format_args!("{maker}"));
        }
        facts.push(UID, format_args!("{}", Hex(self.uid.bytes())));
        if !self.known.missing.is_empty() {
            facts.push(What::MissingList.words(), format_args!("{}", self.known.missing));
        }
        facts
    }

    /// Who made the chip. The others have their name in a list on the SD card, and so in what is [`Known`].
    pub(crate) fn maker(&self) -> Option<&str> {
        match (self.kind, self.maker_code()) {
            (Kind::Felica(_), _) => Some("Sony"),
            (_, Some(code)) => common_maker(code).or(self.known.maker.as_ref().map(Text::as_str)),
            _ => None,
        }
    }
}

/// Those that made nearly all cards that people have, each with its short name.
pub(crate) const fn common_maker(code: u8) -> Option<&'static str> {
    Some(match code {
        0x02 => "ST",
        0x04 => "NXP",
        0x05 => "Infineon",
        0x07 => "TI",
        0x08 => "Fujitsu",
        0x16 => "EM",
        0x1D => "Shanghai Fudan",
        _ => return None,
    })
}

impl Tag for InHand {
    type Does = Does;

    const SORT: Sort = Sort::Card;

    fn icon(&self) -> Icon {
        Icon::Card
    }

    fn kind(&self) -> Line {
        Line::of(self.kind_of_file(Language::English).as_str())
    }

    fn title(&self) -> Line {
        self.title(Style::plain(Language::English))
    }

    fn facts(&self, language: Language) -> Facts {
        self.details(Style::plain(language))
    }

    fn rows(&self, menu: Menu) -> &'static [Extra<Does>] {
        let is_known = self.known.name.is_some();
        let (has_use, has_rest) = match menu {
            Menu::Found => (self.second() != Second::Use, false),
            // One that nobody knows waits for that on the screen before.
            Menu::Saved | Menu::File => (is_known, !self.is_whole() && self.has.is_locked),
        };
        let has_use = has_use && self.kind.acts() != Acts::Never;
        rows(has_use, has_rest, self.kind.can_copy(), self.kind.has_numbers())
    }
}

/// The name of a file without its folder and its ending.
pub(crate) fn stem(path: &str) -> &str {
    let name = path.rsplit_once('/').map_or(path, |(_, name)| name);
    [ENDING, CHANGES].iter().find_map(|end| without(name, end)).unwrap_or(name)
}

/// What is before this ending. `Casa.NFC` ends with ".nfc" too, as for whoever opens it.
pub(crate) fn without<'a>(path: &'a str, end: &str) -> Option<&'a str> {
    let (stem, last) = path.split_at_checked(path.len().checked_sub(end.len())?)?;
    last.eq_ignore_ascii_case(end).then_some(stem)
}

pub(crate) fn folder(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(folder, _)| folder)
}

/// The numbers of a card, while the person types them.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub struct Numbers {
    pub uid: Uid,
    pub answers: Option<([u8; 2], u8)>,
}

/// One of the [`Numbers`].
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Number {
    Uid,
    Atqa,
    Sak,
}

impl Numbers {
    pub fn of<Names>(hand: &InHand<Names>) -> Self {
        Self { uid: hand.uid, answers: hand.answers }
    }

    pub const fn rows(&self) -> &'static [Number] {
        match self.answers {
            Some(_) => &[Number::Uid, Number::Atqa, Number::Sak],
            None => &[Number::Uid],
        }
    }

    pub fn get(&self, number: Number) -> Uid {
        match (number, self.answers) {
            (Number::Atqa, Some((atqa, _))) => Uid::new(&atqa),
            (Number::Sak, Some((_, sak))) => Uid::new(&[sak]),
            _ => self.uid,
        }
    }

    /// What was typed, or None when it is not as long as the one before, or a card cannot have it.
    pub fn with(mut self, number: Number, digits: &str) -> Option<Self> {
        let length = self.get(number).bytes().len();
        let mut bytes = [0; 10];
        for (at, byte) in bytes.get_mut(..length)?.iter_mut().enumerate() {
            *byte = u8::from_str_radix(digits.get(2 * at..2 * at + 2)?, 16).ok()?;
        }
        match (number, &mut self.answers) {
            (Number::Atqa, Some((atqa, _))) => *atqa = [bytes[0], bytes[1]],
            (Number::Sak, Some((_, sak))) => *sak = bytes[0],
            _ => self.uid = Uid::new(&bytes[..length]),
        }
        Some(self)
    }
}

impl Number {
    pub const fn words(self) -> Both {
        match self {
            Self::Uid => UID,
            Self::Atqa => Both("ATQA", "ATQA"),
            Self::Sak => Both("SAK", "SAK"),
        }
    }
}

/// A card that the person makes from nothing.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum New {
    Ultralight(Model, bool),
    /// Nothing but its numbers.
    A {
        is_long: bool,
    },
}

impl New {
    /// Those that people make come first.
    pub const ALL: [Self; 15] = [
        Self::Ultralight(Model::Ntag215, false),
        Self::Ultralight(Model::Ntag213, false),
        Self::Ultralight(Model::Ntag216, false),
        Self::Ultralight(Model::Ultralight, false),
        Self::Ultralight(Model::Ultralight11, false),
        Self::Ultralight(Model::Ultralight11, true),
        Self::Ultralight(Model::Ultralight21, false),
        Self::Ultralight(Model::Ultralight21, true),
        Self::Ultralight(Model::Ntag203, false),
        Self::Ultralight(Model::NtagI2c1k, false),
        Self::Ultralight(Model::NtagI2c2k, false),
        Self::Ultralight(Model::NtagI2cPlus1k, false),
        Self::Ultralight(Model::NtagI2cPlus2k, false),
        Self::A { is_long: true },
        Self::A { is_long: false },
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Ultralight(model, is_large) => label(model, is_large),
            Self::A { .. } => "NFC-A",
        }
    }
}
