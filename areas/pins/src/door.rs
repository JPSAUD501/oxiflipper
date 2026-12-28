// SPDX-License-Identifier: GPL-3.0-only

//! A reader of doors, by its wires: the codes that come out of it when somebody shows it a card.

use core::fmt::Write as _;

use oxiflipper_design::{
    Action, Content, Detail, Details, Fact, Icon, Line, List, Name, Picture, Row, Scroll, Signal, Text, Touch, View,
    leap,
};
use oxiflipper_ports::DoorCode;
use oxiflipper_ui::{Both, Change, Nature, Says, Shown, Sight, Stays, Told, words::common};

use crate::{
    options::Options,
    tool::{Near, Tool, Went, Wires, is_back, is_move, message, turn},
    words,
    work::{Does, Found, Keep, Supply, Unread},
};

const SHOW_CARD: Both = Both("Show it a card", "Mostre um cartão");
const PART_MISSING: Both = Both("Part of the card is missing", "Faltou parte do cartão");
const SHOW_AGAIN: Both = Both("Show it again", "Mostre de novo");
const CHECK_WIRES: Both = Both("Check D0 and D1", "Confira D0 e D1");
const KEY_UNREAD: Both = Both("The key was not read right", "A chave não foi lida direito");
const HOLD_STILL: Both = Both("Hold it still", "Segure firme");
const TWO_AT_ONCE: Both = Both("Two at once", "Dois ao mesmo tempo");
const SHOW_ONE: Both = Both("Show one", "Mostre um");
const CODES_COME: Both = Both("Its codes come here", "Os códigos aparecem aqui");
/// As they are printed on a reader. The last is for one that pretends to be an iButton key.
const WIRES: Wires<'static> = &[(1, "5V"), (2, "D1"), (4, "D0"), (8, "GND"), (17, "1-Wire")];
const WIRING: Content<'static> = message(Picture::Pins(WIRES), "", "");
const GIVE_5V: Both = Both("Give 5 V", "Ligar 5 V");
const LISTEN_MORE: Both = Both("Listen more", "Ouvir mais");
const LISTEN: Both = Both("Listen", "Ouvir");
const CAME_BY: Both = Both("Came by", "Veio por");
const BITS: Both = Both("Bits", "Bits");
const FACILITY: Both = Both("Facility", "Local");
const CARD_NUMBER: Both = Both("Card number", "N. do cartão");

/// How many codes stay.
const MOST: usize = 64;

/// What a reader said.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Stays)]
pub struct Code {
    /// The last bit of a card is the lowest. The first byte of a Dallas key is the highest.
    pub value: u64,
    pub bits: u8,
    pub way: Way,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Stays)]
pub enum Way {
    #[default]
    Wiegand,
    /// The contact of a key, which readers of doors can pretend to be.
    Dallas,
}

impl From<DoorCode> for Code {
    fn from(code: DoorCode) -> Self {
        Self { value: code.value, bits: code.bits, way: if code.is_key { Way::Dallas } else { Way::Wiegand } }
    }
}

/// What the bits of a card say.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Card {
    pub facility: u16,
    pub number: u32,
}

impl Code {
    /// All of it in hexadecimal, with a digit for each four bits.
    pub fn hex(&self) -> Text<16> {
        let digits = usize::from(self.bits.min(64)).div_ceil(4);
        Text::from_format(format_args!("{:0digits$X}", self.value))
    }

    fn at(&self, from_top: u8, bits: u8) -> u64 {
        let shift = u32::from(self.bits) - u32::from(from_top) - u32::from(bits);
        self.value >> shift & ((1 << bits) - 1)
    }

    /// In the formats that split a card into two numbers.
    pub fn card(&self) -> Option<Card> {
        let facility = match (self.way, self.bits) {
            (Way::Wiegand, 26) => 8,
            (Way::Wiegand, 34 | 37) => 16,
            _ => return None,
        };
        let number = self.at(1 + facility, self.bits - 2 - facility);
        Some(Card { facility: self.at(1, facility) as u16, number: number as u32 })
    }

    /// Whether what checks it is right. There is none for a number of bits that nobody agreed on.
    ///
    /// The first bit makes the first half even, and the last one makes the second half odd. With 37 bits the halves
    /// share the bit in the middle.
    pub fn is_right(&self) -> Option<bool> {
        match (self.way, self.bits) {
            (Way::Dallas, _) => Some(dallas_sum(&self.value.to_be_bytes()) == 0),
            (_, bits @ (26 | 34 | 37)) => {
                let half = bits.div_ceil(2);
                let (first, last) = (self.at(0, half), self.at(bits - half, half));
                Some(first.count_ones() % 2 == 0 && last.count_ones() % 2 == 1)
            }
            // A key of a keypad comes with its opposite before it.
            (_, 8) => Some(self.at(0, 4) ^ self.at(4, 4) == 0xF),
            _ => None,
        }
    }

    /// The two keys of a keypad that are no digits.
    fn key(&self) -> Option<&'static str> {
        let is_key = self.way == Way::Wiegand && (self.bits == 4 || self.bits == 8 && self.is_right() == Some(true));
        match self.value & 0xF {
            0xB if is_key => Some("Enter"),
            0xA if is_key => Some("Escape"),
            _ => None,
        }
    }

    fn how(&self) -> Text<16> {
        match (self.key(), self.way) {
            (Some(key), _) => Text::of(key),
            (None, Way::Dallas) => Text::of("Dallas"),
            (None, Way::Wiegand) => Text::from_format(format_args!("{} bits", self.bits)),
        }
    }
}

/// The checksum of a Dallas key, over all of its eight bytes in the order in which they come. It is 0 when they are right.
fn dallas_sum(bytes: &[u8]) -> u8 {
    bytes
        .iter()
        .fold(0, |sum, byte| (0..8).fold(sum ^ byte, |sum, _| if sum & 1 == 0 { sum >> 1 } else { sum >> 1 ^ 0x8C }))
}

#[derive(Stays)]
pub(crate) struct Door {
    codes: [Code; MOST],
    count: usize,
    selected: usize,
    is_on: bool,
    /// 5 V is on because of this.
    gives_power: bool,
    pub supply: Supply,
    details: Option<Scroll>,
    /// Why the last thing that came is no code, until a key or a code.
    unread: Option<Unread>,
    /// The last codes, for a program.
    pub all: Text<336>,
}

impl Door {
    /// It listens at once, and gives no power.
    pub fn new() -> Self {
        Self {
            codes: [Code::default(); MOST],
            count: 0,
            selected: 0,
            is_on: true,
            gives_power: false,
            supply: Supply::Off,
            details: None,
            unread: None,
            all: Text::default(),
        }
    }

    pub fn codes(&self) -> &[Code] {
        self.codes.get(..self.count).unwrap_or_default()
    }

    fn rows(&self) -> usize {
        // After a stop there is "Listen more", and 5 V.
        self.count + if self.is_on { 0 } else { 2 }
    }

    fn has_power(&self) -> bool {
        self.gives_power || self.supply == Supply::On
    }

    /// Puts the last 16 codes in one text, such as `216611E/26 4B/8`.
    pub fn say_all(&mut self) {
        let mut all = Text::default();
        let codes = self.codes();
        for (at, code) in codes.iter().skip(codes.len().saturating_sub(16)).enumerate() {
            let space = if at == 0 { "" } else { " " };
            let _ = write!(all, "{space}{}/{}", code.hex().as_str(), code.bits);
        }
        self.all = all;
    }

    fn hear(&mut self, code: Code) -> Went {
        self.unread = None;
        let is_at_end = self.selected + 1 >= self.count;
        if self.count == MOST {
            self.codes.rotate_left(1);
            self.count -= 1;
            self.selected = self.selected.saturating_sub(1);
        }
        if let Some(place) = self.codes.get_mut(self.count) {
            *place = code;
            self.count += 1;
        }
        if is_at_end {
            self.selected = self.count - 1;
        }
        Change::Heard(Signal::Done).into()
    }

    fn listen(&mut self, gives_power: bool) -> Went {
        (self.is_on, self.gives_power) = (true, gives_power);
        self.selected = self.count.saturating_sub(1);
        Change::Moved.into()
    }

    fn show_code(&self, scroll: &Scroll, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        let Some(code) = self.codes().get(self.selected) else { return };
        let title = code.hex();
        let bits = Text::<4>::from_format(format_args!("{}", code.bits));
        let card = code.card();
        let number = |number: u32| Text::<12>::from_format(format_args!("{number}"));
        let facility = card.map(|card| number(card.facility.into())).unwrap_or_default();
        let number = card.map(|card| number(card.number)).unwrap_or_default();
        let (way, check) = match code.way {
            Way::Wiegand => ("Wiegand", words::PARITY),
            Way::Dallas => ("Dallas", words::CHECKSUM),
        };
        let check_word =
            code.is_right().map_or("", |is_right| sight.say(if is_right { words::RIGHT } else { words::WRONG }));
        let all = [
            Fact::new(sight.say(CAME_BY), way),
            Fact::new(sight.say(BITS), bits.as_str()),
            Fact::new(sight.say(FACILITY), facility.as_str()),
            Fact::new(sight.say(CARD_NUMBER), number.as_str()),
            Fact::new(sight.say(check), check_word),
        ];
        let mut facts = [Fact::new("", ""); 5];
        let mut count = 0;
        for fact in all.into_iter().filter(|fact| !fact.value.is_empty()) {
            facts[count] = fact;
            count += 1;
        }
        let details = Details { facts: facts.get(..count).unwrap_or_default(), scroll };
        let action = Some(Action::press(sight.say(words::SAVE)));
        to.view("door.code", &View { action, ..View::new(Name(title.as_str()), Content::Details(details)) });
    }
}

impl Tool for Door {
    fn nature(&self) -> Nature {
        let says = match () {
            () if self.details.is_some() || !self.is_on => Says::Nothing,
            () if self.gives_power => Says::Signal(Signal::Sending),
            () => Says::Signal(Signal::Working),
        };
        Nature { says, ..Nature::STILL }
    }

    fn show(&self, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        if let Some(scroll) = &self.details {
            return self.show_code(scroll, to, sight);
        }
        let title = Name(sight.say(words::DOOR));
        let back = self.is_on.then(|| sight.say(common::STOP));
        if self.count == 0 || self.unread.is_some() {
            // It listens before it gives power too, for a reader that has its own.
            let action = match self.is_on {
                _ if self.count > 0 => None,
                true => (!self.has_power()).then(|| Action::press(sight.say(GIVE_5V)).sends()),
                false => Some(Action::press(sight.say(LISTEN))),
            };
            let bits;
            let said = match self.unread {
                None if !self.is_on || !self.has_power() => None,
                None if self.supply == Supply::Comes => Some((sight.say(words::POWER_COMES), CODES_COME)),
                None => Some((sight.say(SHOW_CARD), CODES_COME)),
                Some(Unread::Bits) => Some((sight.say(PART_MISSING), SHOW_AGAIN)),
                Some(Unread::Length(count)) => {
                    bits = Text::<16>::from_format(format_args!("{count} bits"));
                    Some((bits.as_str(), CHECK_WIRES))
                }
                Some(Unread::Check) => Some((sight.say(KEY_UNREAD), HOLD_STILL)),
                Some(Unread::Several) => Some((sight.say(TWO_AT_ONCE), SHOW_ONE)),
            };
            let picture = if self.is_on { Picture::Receiving(Icon::Badge) } else { Picture::Icon(Icon::Badge) };
            let content = said.map_or(WIRING, |(heading, body)| message(picture, heading, sight.say(body)));
            return to.view("door", &View { action, back, ..View::new(title, content) });
        }
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
            if let Some(code) = self.codes().get(at) {
                let (hex, how) = (code.hex(), code.how());
                let open = Action::press(sight.say(common::DETAILS));
                return show(Row::new(Name(hex.as_str()), open).detail(Detail::Text(how.as_str().into())));
            }
            show(if at == self.count {
                Row::of(Action::press(sight.say(LISTEN_MORE)))
            } else {
                let turn = Action::press(sight.say(words::TURN_ON)).sends();
                Row::new(Name(sight.say(words::POWER)), turn).detail(Detail::Switch(self.supply == Supply::On))
            });
        };
        let list = List { count: self.rows(), selected: self.selected, row: &row, empty: None };
        to.view("door", &View { back, ..View::new(title, Content::Menu(list)) });
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, _: &mut Near<'_, '_>) -> Went {
        if is_back(touch) {
            return self.stop();
        }
        if let Some(scroll) = &self.details {
            scroll.touch(touch);
            let code = self.codes().get(self.selected).filter(|_| is_ok);
            return code.map_or(Change::Stay.into(), |code| {
                let name = Line::from_format(format_args!("{} bits {}", code.bits, code.hex().as_str()));
                Went::Save(Keep::Code(*code), name)
            });
        }
        if self.unread.take().is_some() && self.count > 0 {
            return Change::Moved.into();
        }
        if self.count == 0 {
            return if is_ok { self.listen(self.is_on) } else { Change::Stay.into() };
        }
        let after = self.selected.checked_sub(self.count);
        if after == Some(1) && turn(touch, is_ok).is_some() && !matches!(touch, Touch::Repeat(_)) {
            return self.listen(self.supply != Supply::On);
        }
        if is_ok {
            if after == Some(0) {
                return self.listen(false);
            }
            self.gives_power = false;
            self.details = Some(Scroll::default());
            return Change::Opened.into();
        }
        if !is_move(touch) {
            return Change::Stay.into();
        }
        self.selected = leap(self.selected, self.rows(), touch);
        if self.gives_power { Change::Stay } else { Change::Moved }.into()
    }

    fn stop(&mut self) -> Went {
        if self.details.take().is_none() {
            if !self.is_on {
                return Went::Back;
            }
            self.is_on = false;
        }
        (self.gives_power, self.unread) = (false, None);
        Change::Returned.into()
    }

    /// 5 V, which is what did not begin, or what somebody else had.
    fn again(&mut self) {
        (self.is_on, self.gives_power) = (true, self.supply != Supply::On);
    }

    fn does(&self) -> Option<Does> {
        let is_on = self.is_on && self.details.is_none();
        is_on.then_some(Does::HearDoor { gives_power: self.gives_power })
    }

    fn heard(&mut self, does: &Does, told: Told<Found>, _: &mut Near<'_, '_>) -> Went {
        match told {
            Told::Found(Found::Code(code)) => self.hear(code),
            Told::Found(Found::Supply(supply)) => {
                let is_ours = matches!(does, Does::HearDoor { gives_power: true });
                self.supply = match supply {
                    // It is because of this, and not of somebody else.
                    Supply::On if is_ours && self.supply == Supply::Comes => Supply::Off,
                    Supply::On if is_ours => self.supply,
                    supply => supply,
                };
                match supply {
                    Supply::Failed(fault) if is_ours => {
                        (self.supply, self.gives_power) = (Supply::Off, false);
                        Went::NoPower(fault)
                    }
                    _ => Change::Stay.into(),
                }
            }
            Told::Found(Found::Unread(unread)) => {
                self.unread = Some(unread);
                Change::Heard(Signal::Failed).into()
            }
            Told::Over(_) => {
                (self.is_on, self.gives_power, self.unread) = (false, false, None);
                Change::Returned.into()
            }
            _ => Change::Stay.into(),
        }
    }
}

impl Door {
    pub fn scenes(give: &mut dyn FnMut(&'static str, Self)) {
        let codes = [
            Code { value: 0x2_16_61_1E, bits: 26, way: Way::Wiegand },
            Code { value: 0x4B, bits: 8, way: Way::Wiegand },
            Code { value: 0x01_23_45_67_89_AB_CD_EF, bits: 64, way: Way::Dallas },
        ];
        let with = |selected, is_on| {
            let mut door = Self::new();
            for (place, code) in door.codes.iter_mut().zip(codes) {
                *place = code;
            }
            Self { count: codes.len(), selected, is_on, ..door }
        };
        give("", Self::new());
        give("power-on", Self { supply: Supply::On, ..Self::new() });
        give("giving", Self { gives_power: true, ..Self::new() });
        give("stopped", Self { is_on: false, ..Self::new() });
        give("power-comes", Self { gives_power: true, supply: Supply::Comes, ..Self::new() });
        for (words, unread) in [
            ("missing", Unread::Bits),
            ("length", Unread::Length(25)),
            ("key", Unread::Check),
            ("several", Unread::Several),
        ] {
            give(words, Self { unread: Some(unread), ..Self::new() });
        }
        give("codes", with(2, true));
        give("codes-stopped", with(4, false));
        give("", Self { details: Some(Scroll::default()), ..with(0, true) });
        give("dallas", Self { details: Some(Scroll::default()), ..with(2, true) });
    }
}

#[cfg(test)]
mod tests {
    use super::{Card, Code, Way};

    fn wiegand(value: u64, bits: u8) -> Code {
        Code { value, bits, way: Way::Wiegand }
    }

    /// Only from our reading of the formats: no reader was at hand.
    #[test]
    fn a_card_is_split_and_checked() {
        let card = wiegand(1 << 25 | 11 << 17 | 12447 << 1 | 1, 26);
        assert_eq!((card.card(), card.is_right()), (Some(Card { facility: 11, number: 12447 }), Some(true)));
        for bits in [26, 34, 37] {
            let codes = || (0..4u64).map(|ends| wiegand(ends >> 1 << (bits - 1) | 0x0B_30_9F << 1 | ends & 1, bits));
            assert_eq!(codes().filter(|code| code.is_right() == Some(true)).count(), 1, "{bits}");
        }
        assert_eq!(wiegand(0x1234, 13).is_right(), None);
    }

    #[test]
    fn a_keypad_says_which_key() {
        assert_eq!(wiegand(0xB, 4).how().as_str(), "Enter");
        assert_eq!(wiegand(0x5A, 8).how().as_str(), "Escape");
        assert_eq!(wiegand(0xC3, 8).how().as_str(), "8 bits");
    }

    #[test]
    fn a_dallas_key_has_a_checksum() {
        // The example of the application note 27 of Maxim.
        let key = Code { value: 0x02_1C_B8_01_00_00_00_A2, bits: 64, way: Way::Dallas };
        assert_eq!(key.is_right(), Some(true));
        assert_eq!(Code { value: key.value ^ 0x100, ..key }.is_right(), Some(false));
    }
}
