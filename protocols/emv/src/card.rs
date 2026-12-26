// SPDX-License-Identifier: GPL-3.0-only

use core::fmt;

use oxiflipper_stays::Stays;
use oxiflipper_nfc::Bytes;

use crate::tags::{self, Lengths};

/// Nothing of what is read is in what these print for debugging, so that no log can have it.
macro_rules! is_private {
    ($($name:ident),*) => {
        $(impl fmt::Debug for $name {
            fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
                out.debug_struct(stringify!($name)).finish_non_exhaustive()
            }
        })*
    };
}

is_private!(Card, Application, Name, Number, Payment);

/// How many applications of one card are kept. Most have one, and some have a second for another country.
pub const MOST_APPLICATIONS: usize = 6;
/// How many payments are kept. A card has room for 10 or so. Momentum crashes on the 16th.
pub const MOST_PAYMENTS: usize = 32;

/// What a card says about itself. What it did not say is not there, and most cards leave something out.
#[derive(Clone, Default, Stays)]
pub struct Card {
    pub(crate) applications: [Application; MOST_APPLICATIONS],
    /// Which of them the rest is about.
    pub(crate) chosen: usize,
    pub(crate) name: Name,
    pub(crate) holder: Name,
    pub(crate) number: Number,
    pub(crate) profile: [u8; 2],
    /// In the order of a file, which has the last two digits first.
    pub(crate) country: [u8; 2],
    pub(crate) currency: [u8; 2],
    /// Year, month and day, two digits each. Zeros are what is not known.
    pub(crate) expires: [u8; 3],
    pub(crate) effective: [u8; 3],
    pub(crate) pin_tries: Option<u8>,
    pub(crate) counter: Option<u16>,
    pub(crate) last_online: Option<u16>,
    pub(crate) payments: [Payment; MOST_PAYMENTS],
    pub(crate) payment_count: usize,
    pub(crate) has_more_payments: bool,
    pub(crate) is_cut: bool,
}

/// One of the things that a card can pay with, such as debit and credit.
#[derive(Clone, Default, PartialEq, Eq, Stays)]
pub struct Application {
    /// Who made it, and which one it is. Empty is no application.
    pub id: Bytes<16>,
    pub label: Name,
    /// Which one the card wants to be taken first. It is the one with the lowest number.
    pub priority: Option<u8>,
}

/// Text that comes from the card, or from a file. Whoever shows it says so.
#[derive(Clone, Default, PartialEq, Eq, Stays)]
pub struct Name(Bytes<{ Name::LONGEST }>);

/// The number that is printed on the card.
#[derive(Clone, Default, PartialEq, Eq, Stays)]
pub struct Number(pub(crate) Bytes<10>);

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct Date {
    pub year: u16,
    pub month: u8,
    /// The short form of a date, which a magnetic stripe has, leaves it out.
    pub day: Option<u8>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Time {
    pub hour: u8,
    pub minute: u8,
    pub second: u8,
}

/// A payment that the card remembers. Each card decides what it writes down.
#[derive(Clone, Copy, Default, PartialEq, Eq, Stays)]
pub struct Payment {
    pub(crate) bytes: [u8; Payment::SIZE],
    /// Which of them the card gave, one bit for each part.
    pub(crate) known: u8,
}

impl Card {
    /// What the card offers. The number of one is its place here.
    pub fn applications(&self) -> impl Iterator<Item = &Application> {
        self.applications.iter().take_while(|application| !application.id.is_empty())
    }

    /// The one that the rest is about.
    pub fn application(&self) -> Option<&Application> {
        self.applications.get(self.chosen).filter(|application| !application.id.is_empty())
    }

    /// What the maker of the card would rather call the application than by its label.
    pub fn name(&self) -> &Name {
        &self.name
    }

    /// Few cards say it without contacts.
    pub fn holder(&self) -> &Name {
        &self.holder
    }

    pub fn number(&self) -> Option<&Number> {
        (!self.number.0.is_empty()).then_some(&self.number)
    }

    /// Whose card it is, as a number of ISO 3166.
    pub fn country(&self) -> Option<u16> {
        code(swapped(self.country))
    }

    /// As a number of ISO 4217.
    pub fn currency(&self) -> Option<u16> {
        code(swapped(self.currency))
    }

    /// The last day on which it is good.
    pub fn expires(&self) -> Option<Date> {
        date(self.expires)
    }

    /// The first day on which it is good.
    pub fn effective(&self) -> Option<Date> {
        date(self.effective)
    }

    /// How it wants to pay: its application interchange profile. None is when it did not say.
    pub fn profile(&self) -> Option<[u8; 2]> {
        (self.profile != [0; 2]).then_some(self.profile)
    }

    /// Whether the card is in a phone or a watch, as Momentum tells it.
    pub fn is_mobile(&self) -> bool {
        self.profile[1] & 0x40 != 0
    }

    /// How often a wrong PIN can still be given.
    pub fn pin_tries(&self) -> Option<u8> {
        self.pin_tries
    }

    /// How many payments were begun, those that came to nothing too.
    pub fn counter(&self) -> Option<u16> {
        self.counter
    }

    /// What the counter was when the bank last heard of the card.
    pub fn last_online(&self) -> Option<u16> {
        self.last_online
    }

    /// The last ones first, when the card does as the standard says.
    pub fn payments(&self) -> &[Payment] {
        &self.payments[..self.payment_count]
    }

    /// Whether the card was heard to the end. If not, what is missing here can still be on the card.
    pub fn is_whole(&self) -> bool {
        !self.is_cut && !self.has_more_payments
    }

    /// Whether it has payments that there was no room for.
    pub fn has_more_payments(&self) -> bool {
        self.has_more_payments
    }

    /// Takes what is known out of an answer.
    pub(crate) fn learn(&mut self, tag: u32, value: &[u8]) {
        match tag {
            tags::NAME => self.name = Name::of_application(value),
            tags::HOLDER => {
                // A card that does not want to say it has spaces and a slash there.
                if value.iter().any(u8::is_ascii_alphanumeric) {
                    self.holder = Name::of_card(value.trim_ascii_end());
                }
            }
            tags::NUMBER if (1..=10).contains(&value.len()) => {
                self.number = Number::default();
                self.number.0.extend(value);
            }
            tags::TRACK_2 | tags::TRACK_2_OF_STRIPE => self.learn_track(value),
            tags::PROFILE => copy(&mut self.profile, value),
            tags::COUNTRY => self.country = value.try_into().map_or(self.country, swapped),
            tags::CURRENCY => self.currency = value.try_into().map_or(self.currency, swapped),
            tags::EXPIRES => copy(&mut self.expires, value),
            tags::EFFECTIVE => copy(&mut self.effective, value),
            tags::PIN_TRIES => self.pin_tries = value.first().copied(),
            tags::COUNTER => self.counter = <[u8; 2]>::try_from(value).ok().map(u16::from_be_bytes),
            tags::LAST_ONLINE => self.last_online = <[u8; 2]>::try_from(value).ok().map(u16::from_be_bytes),
            _ => {}
        }
    }

    /// The second track of a magnetic stripe: the number, the letter D, and the year and month until which it is good.
    fn learn_track(&mut self, track: &[u8]) {
        let half = |at: usize| track.get(at / 2).map(|byte| if at.is_multiple_of(2) { byte >> 4 } else { byte & 0x0F });
        let byte = |at: usize| Some(half(at)? << 4 | half(at + 1)?);
        let Some(end) = (0..track.len() * 2).find(|at| half(*at) == Some(0x0D)) else { return };
        if self.number.0.is_empty() && (1..=Number::MOST_DIGITS).contains(&end) {
            (0..end / 2).filter_map(|at| byte(2 * at)).for_each(|byte| self.number.0.push(byte));
            if end % 2 == 1 {
                self.number.0.push(half(end - 1).unwrap_or_default() << 4 | Number::NOTHING);
            }
        }
        if let ([0, 0, 0], Some(year), Some(month)) = (self.expires, byte(end + 1), byte(end + 3)) {
            self.expires = [year, month, 0];
        }
    }

    pub(crate) fn add_payment(&mut self, payment: Payment) {
        match self.payments.get_mut(self.payment_count) {
            Some(place) => {
                *place = payment;
                self.payment_count += 1;
            }
            None => self.has_more_payments = true,
        }
    }
}

impl Name {
    pub const LONGEST: usize = 26;

    /// The letters that these cards may use. Whatever else comes is a question mark, so that it cannot do anything in a
    /// file or on a screen.
    pub(crate) fn of_card(bytes: &[u8]) -> Self {
        let mut name = Bytes::new();
        let letters = bytes.iter().take(Self::LONGEST);
        letters.for_each(|byte| name.push(if matches!(byte, b' '..=b'~') { *byte } else { b'?' }));
        Self(name)
    }

    /// Of an application, which is shorter. Momentum has no room for more when it opens the file.
    pub(crate) fn of_application(bytes: &[u8]) -> Self {
        Self::of_card(bytes.get(..16).unwrap_or(bytes))
    }

    /// None is when it is too long.
    pub(crate) fn of_file(text: &str) -> Option<Self> {
        let mut name = Bytes::new();
        name.extend(text.as_bytes());
        (!name.is_cut()).then_some(Self(name))
    }

    pub fn as_str(&self) -> &str {
        str::from_utf8(&self.0).unwrap_or_default()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

impl Number {
    pub const MOST_DIGITS: usize = 19;
    /// In the place of a digit, after the last one.
    const NOTHING: u8 = 0x0F;

    /// Up to [19](Self::MOST_DIGITS) of them, from 0 to 9.
    pub fn digits(&self) -> impl Iterator<Item = u8> {
        self.0.iter().flat_map(|byte| [byte >> 4, byte & 0x0F]).take_while(|digit| *digit < 10)
    }
}

/// Where each part of a payment is, in the order of the file, and what the card calls it.
const PARTS: [(u32, usize, usize); 6] = [
    (tags::COUNTER, 0, 2),
    (tags::AMOUNT, 2, 6),
    (tags::PAYMENT_CURRENCY, 8, 2),
    (tags::TERMINAL_COUNTRY, 10, 2),
    (tags::DATE, 12, 3),
    (tags::TIME, 15, 3),
];

impl Payment {
    pub(crate) const SIZE: usize = 18;

    /// From a record of a card, which has the values one after the other in the order of its format. None is when there
    /// is nothing in it that anybody could tell.
    pub(crate) fn of_card(record: &[u8], format: &[u8]) -> Option<Self> {
        let mut payment = Self::default();
        let mut rest = record;
        for (tag, length) in Lengths(format) {
            let (value, after) = rest.split_at_checked(length)?;
            rest = after;
            if let Some(part) = PARTS.iter().position(|part| part.0 == tag)
                && length == PARTS[part].2
            {
                payment.bytes[PARTS[part].1..][..length].copy_from_slice(value);
                payment.known |= 1 << part;
            }
        }
        (payment.known != 0).then_some(payment)
    }

    /// From a line of a file, where None is a byte that is not known. A part of which some is missing is not there.
    pub(crate) fn of_file(bytes: [Option<u8>; Self::SIZE]) -> Self {
        let mut payment = Self::default();
        for (part, (_, start, length)) in PARTS.into_iter().enumerate() {
            let place = &mut payment.bytes[start..][..length];
            if bytes[start..][..length].iter().all(Option::is_some) {
                place.iter_mut().zip(&bytes[start..]).for_each(|(place, byte)| *place = byte.unwrap_or_default());
                payment.known |= 1 << part;
            }
        }
        payment
    }

    /// A byte as a file has it.
    pub(crate) fn byte(&self, at: usize) -> Option<u8> {
        let part = PARTS.iter().position(|(_, start, length)| (*start..start + length).contains(&at))?;
        (self.known >> part & 1 != 0).then(|| self.bytes[at])
    }

    fn part<const LENGTH: usize>(&self, tag: u32) -> Option<[u8; LENGTH]> {
        let part = PARTS.iter().position(|part| part.0 == tag)?;
        let bytes = self.bytes[PARTS[part].1..].first_chunk()?;
        (self.known >> part & 1 != 0).then_some(*bytes)
    }

    /// What the [counter of the card](Card::counter) was.
    pub fn counter(&self) -> Option<u16> {
        self.part(tags::COUNTER).map(u16::from_be_bytes)
    }

    /// In the smallest unit of its currency, such as cents.
    pub fn amount(&self) -> Option<u64> {
        let bytes: [u8; 6] = self.part(tags::AMOUNT)?;
        bytes.into_iter().try_fold(0, |amount, byte| Some(amount * 100 + u64::from(decimal(byte)?)))
    }

    /// As a number of ISO 4217.
    pub fn currency(&self) -> Option<u16> {
        self.part(tags::PAYMENT_CURRENCY).and_then(code)
    }

    /// Where it was, as a number of ISO 3166.
    pub fn country(&self) -> Option<u16> {
        self.part(tags::TERMINAL_COUNTRY).and_then(code)
    }

    pub fn date(&self) -> Option<Date> {
        self.part(tags::DATE).and_then(date)
    }

    pub fn time(&self) -> Option<Time> {
        let [hour, minute, second] = self.part(tags::TIME)?.map(decimal);
        Some(Time {
            hour: hour.filter(|hour| *hour < 24)?,
            minute: minute.filter(is_sixtieth)?,
            second: second.filter(is_sixtieth)?,
        })
    }
}

fn is_sixtieth(number: &u8) -> bool {
    *number < 60
}

/// Two digits in one byte.
fn decimal(byte: u8) -> Option<u8> {
    (byte >> 4 < 10 && byte & 0x0F < 10).then_some((byte >> 4) * 10 + (byte & 0x0F))
}

fn swapped([first, second]: [u8; 2]) -> [u8; 2] {
    [second, first]
}

/// Three digits in two bytes. Zero is what a card or a file has when it does not know.
fn code([high, low]: [u8; 2]) -> Option<u16> {
    let code = u16::from(decimal(high)?) * 100 + u16::from(decimal(low)?);
    (code != 0).then_some(code)
}

fn date([year, month, day]: [u8; 3]) -> Option<Date> {
    let month = decimal(month).filter(|month| (1..=12).contains(month))?;
    let day = decimal(day).filter(|day| (1..=31).contains(day));
    Some(Date { year: 2000 + u16::from(decimal(year)?), month, day })
}

fn copy<const LENGTH: usize>(place: &mut [u8; LENGTH], value: &[u8]) {
    if let Ok(value) = value.try_into() {
        *place = value;
    }
}
