// SPDX-License-Identifier: GPL-3.0-only

//! The part of a file that is only of bank cards.
//!
//! After Momentum's lines come some of our own, for what it reads and forgets: the counters and the payments, and that a
//! card left before the end. It passes over them, so both open the file.

use core::fmt::{self, Display, Write};

use oxiflipper_files::{Data, Error, Fault, Items, Line, Part, Value, hex_byte, write_hex};
use oxiflipper_nfc::Protocol;
use oxiflipper_nfc::blocks::{self, CardA};
use oxiflipper_nfc::file::{Head, Load, Stored, bytes};

use crate::{Card, MOST_PAYMENTS, Name, Payment};

const HOLDER: &str = "Cardholder name";
const NAME: &str = "Application name";
const LABEL: &str = "Application label";
const NUMBER: &str = "PAN";
const NUMBER_LENGTH: &str = "PAN length";
const ID: &str = "AID";
const ID_LENGTH: &str = "AID length";
const PROFILE: &str = "Application interchange profile";
const COUNTRY: &str = "Country code";
const CURRENCY: &str = "Currency code";
const EXPIRES: [&str; 3] = ["Expiration year", "Expiration month", "Expiration day"];
const EFFECTIVE: [&str; 3] = ["Effective year", "Effective month", "Effective day"];
const PIN_TRIES: &str = "PIN try counter";
/// What the line of the PIN has when the card did not say.
const NO_PIN_TRIES: u8 = 0xFF;

const COUNTER: &str = "Transaction counter";
const LAST_ONLINE: &str = "Last online transaction counter";
const PAYMENT: &str = "Transaction ";
/// Only there when it is false.
const IS_WHOLE: &str = "Read to the end";
/// A byte of a payment that the card did not give.
const UNKNOWN: &str = "??";

/// The first words of a line.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Key {
    Name(&'static str),
    /// From 1 on.
    Payment(usize),
}

impl From<&'static str> for Key {
    fn from(name: &'static str) -> Self {
        Self::Name(name)
    }
}

impl oxiflipper_files::Key for Key {}

impl Display for Key {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Name(name) => out.write_str(name),
            Self::Payment(number) => write!(out, "{PAYMENT}{number}"),
        }
    }
}

impl Items for Payment {
    fn count(&self) -> usize {
        Self::SIZE
    }

    fn write(&self, at: usize, out: &mut dyn Write) -> fmt::Result {
        match self.byte(at) {
            Some(byte) => write_hex(byte, out),
            None => out.write_str(UNKNOWN),
        }
    }
}

/// What a file has: how the card talks, and what it says as a bank card.
#[derive(Clone, Copy, Debug)]
pub struct Saved<'a>(pub &'a CardA, pub &'a Card);

impl Stored for Saved<'_> {
    type Key = Key;

    fn protocol(&self) -> Protocol {
        Protocol::Emv
    }

    fn uid(&self) -> &[u8] {
        self.0.identity.uid.bytes()
    }

    fn part(&self) -> impl Iterator<Item = Line<'_, Key>> {
        let Self(talk, card) = self;
        let application = &card.applications[card.chosen];
        let lines = [
            Line::Comment("EMV specific data:"),
            Line::Empty,
            field(HOLDER, Data::Text(card.holder.as_str())),
            field(NAME, Data::Text(card.name.as_str())),
            field(LABEL, Data::Text(application.label.as_str())),
            number(NUMBER_LENGTH, card.number.0.len()),
            field(NUMBER, Data::Bytes(&card.number.0)),
            number(ID_LENGTH, application.id.len()),
            field(ID, Data::Bytes(&application.id)),
            field(PROFILE, Data::Bytes(&card.profile)),
            field(COUNTRY, Data::Bytes(&card.country)),
            field(CURRENCY, Data::Bytes(&card.currency)),
        ];
        let dates = EXPIRES.into_iter().zip(card.expires.chunks(1));
        let dates = dates.chain(EFFECTIVE.into_iter().zip(card.effective.chunks(1)));
        let end = [
            Some(number(PIN_TRIES, card.pin_tries.unwrap_or(NO_PIN_TRIES).into())),
            card.counter.map(|counter| number(COUNTER, counter.into())),
            card.last_online.map(|counter| number(LAST_ONLINE, counter.into())),
        ];
        let payments = card.payments().iter().enumerate();
        let payments = payments.map(|(at, payment)| Line::Field(Key::Payment(at + 1), Data::Items(payment)));
        talk.identity
            .lines()
            .chain(talk.ats.lines())
            .chain(lines)
            .chain(dates.map(|(key, byte)| field(key, Data::Bytes(byte))))
            .chain(end.into_iter().flatten())
            .chain(payments)
            .chain((!card.is_whole()).then_some(field(IS_WHOLE, Data::Switch(false))))
    }
}

fn field<'a>(key: &'static str, data: Data<'a>) -> Line<'a, Key> {
    Line::Field(Key::Name(key), data)
}

fn number(key: &'static str, number: usize) -> Line<'static, Key> {
    field(key, Data::Number(number as u32))
}

/// Without one of these, Momentum opens no file. The three names can be missing, as they are for most cards.
const NEEDED: [&str; 14] = [
    NUMBER_LENGTH,
    NUMBER,
    ID_LENGTH,
    ID,
    PROFILE,
    COUNTRY,
    CURRENCY,
    EXPIRES[0],
    EXPIRES[1],
    EXPIRES[2],
    EFFECTIVE[0],
    EFFECTIVE[1],
    EFFECTIVE[2],
    PIN_TRIES,
];
const OTHERS: [&str; 6] = [HOLDER, NAME, LABEL, COUNTER, LAST_ONLINE, IS_WHOLE];

/// Reads a file of a bank card.
#[derive(Default, Debug)]
pub struct Loading {
    talk: blocks::Loading,
    card: Card,
    /// How long the number and the name of the application are, as their own lines say.
    lengths: [u32; 2],
    /// Which lines were there, one bit for each.
    seen: u32,
}

impl Loading {
    /// How the card talks. It is only known once the file was [over](Load::finish).
    pub fn talk(&self) -> Option<CardA> {
        self.talk.card()
    }

    pub fn card(&self) -> &Card {
        &self.card
    }

    pub fn into_card(self) -> Card {
        self.card
    }

    fn read_payment(&mut self, number: usize, value: Value<'_>) -> Result<bool, Error> {
        // They come one after the other, so any other number is one that was there before.
        if number != self.card.payment_count + 1 {
            return Ok(false);
        }
        if number > MOST_PAYMENTS {
            self.card.has_more_payments = true;
            return Ok(true);
        }
        let byte = |word| if word == UNKNOWN { Ok(None) } else { hex_byte(word).map(Some) };
        self.card.add_payment(Payment::of_file(value.list(byte).all()?));
        Ok(true)
    }
}

fn name(value: Value<'_>) -> Result<Name, Error> {
    Name::of_file(value.beginning()).ok_or(value.error(Fault::TooLong))
}

fn short(value: Value<'_>) -> Result<u16, Error> {
    value.numbers().one()
}

impl Load for Loading {
    fn open(&mut self, head: &Head) -> Result<(), Fault> {
        *self = Self::default();
        self.talk.open(head)
    }

    fn read(&mut self, part: &Part<'_>) -> Result<bool, Error> {
        if self.talk.read(part)? {
            return Ok(true);
        }
        let Some(field) = part.field else { return Ok(false) };
        let (key, value) = (field.key, field.value);
        if let Some(number) = key.strip_prefix(PAYMENT).and_then(|number| number.parse().ok()) {
            return self.read_payment(number, value);
        }
        let Some(at) = NEEDED.iter().chain(&OTHERS).position(|known| *known == key) else { return Ok(false) };
        if self.seen >> at & 1 != 0 {
            return Ok(false);
        }
        self.seen |= 1 << at;
        let card = &mut self.card;
        match key {
            HOLDER => card.holder = name(value)?,
            NAME => card.name = name(value)?,
            LABEL => card.applications[0].label = name(value)?,
            NUMBER_LENGTH => self.lengths[0] = value.numbers().one()?,
            NUMBER => card.number.0 = bytes(value)?,
            ID_LENGTH => self.lengths[1] = value.numbers().one()?,
            ID => card.applications[0].id = bytes(value)?,
            PROFILE => card.profile = value.bytes().all()?,
            COUNTRY => card.country = value.bytes().all()?,
            CURRENCY => card.currency = value.bytes().all()?,
            PIN_TRIES => {
                // Momentum writes four bytes from where it has this one. The last two are the counter of the card.
                let [tries, _, low, high] = value.numbers::<u32>().one()?.to_le_bytes();
                card.pin_tries = (tries != NO_PIN_TRIES).then_some(tries);
                let counter = u16::from_le_bytes([low, high]);
                card.counter = card.counter.or((counter != 0).then_some(counter));
            }
            COUNTER => card.counter = Some(short(value)?),
            LAST_ONLINE => card.last_online = Some(short(value)?),
            IS_WHOLE => card.is_cut = !value.switches().one()?,
            _ => {
                let dates = EXPIRES.iter().zip(&mut card.expires).chain(EFFECTIVE.iter().zip(&mut card.effective));
                for (_, place) in dates.filter(|(date, _)| **date == key) {
                    *place = value.bytes().one()?;
                }
            }
        }
        Ok(true)
    }

    fn finish(&mut self) -> Result<(), Fault> {
        self.talk.finish()?;
        if let Some(missing) = NEEDED.iter().enumerate().find(|(at, _)| self.seen >> at & 1 == 0) {
            return Err(Fault::Missing(missing.1));
        }
        for (said, bytes) in self.lengths.iter().zip([&*self.card.number.0, &*self.card.applications[0].id]) {
            match (*said as usize).cmp(&bytes.len()) {
                core::cmp::Ordering::Greater => return Err(Fault::TooFew),
                core::cmp::Ordering::Less => return Err(Fault::TooMany),
                core::cmp::Ordering::Equal => {}
            }
        }
        Ok(())
    }
}
