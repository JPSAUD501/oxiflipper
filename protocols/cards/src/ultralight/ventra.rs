// SPDX-License-Identifier: GPL-3.0-only

//! Ventra, the paper tickets of Chicago, which are an Ultralight EV1. Its plastic cards are a DESFire that says nothing.
//!
//! hazardousvoltage worked it out for Momentum's `ventra.c`, with what lenrek.net and Metrodroid have on the tickets of
//! other cities by the same maker. Momentum keeps what it learned from the last ticket, and mixes it into the next one.

use oxiflipper_ultralight::Card;

use crate::{Date, Moment, Time};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Ventra {
    pub product: Product,
    /// After this day it is over, even if nobody used it.
    pub expires: Date,
    /// Until when the rides or days that were begun are good. It is the start of [`expires`](Self::expires) for a ticket
    /// that is new.
    pub valid_until: Moment,
    /// The machine that sold it.
    pub machine: u16,
    /// How many times it was written so far, the sale counted.
    pub count: u8,
    /// The last one first.
    pub uses: [Option<Use>; 2],
    /// The byte of which bits only go on, one for each ride.
    punched: u8,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Product {
    /// One ride with two changes.
    Single,
    OneDay,
    ThreeDays,
    /// It is read as one of the passes for some days.
    Other(u8),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Use {
    pub kind: UseKind,
    /// None is a time that there is not.
    pub at: Option<Moment>,
    /// The number of the machine, the station or the stop.
    pub place: u16,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum UseKind {
    Purchase,
    Train,
    Bus,
    Other(u8),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum State {
    New,
    Active,
    Used,
    Expired,
    Unknown,
}

/// What an entry with a ride has, and one with a sale has not.
const RIDE: u16 = 6;
const TICKET_MINUTES: i64 = 120;

/// One of the two places that are written by turns.
struct Entry {
    kind: u16,
    sequence: u8,
    /// Until when a pass is good, in days before the ticket expires and in minutes of that day.
    end: (u8, u16),
    /// How many minutes ago the first ride was.
    active: u8,
    at: Option<Moment>,
    place: u16,
    line: u8,
}

impl Entry {
    fn new(card: &Card, page: u16, expires: Date) -> Option<Self> {
        let [low, high, day, _] = card.page(page)?;
        let [first, second, third, active] = card.page(page + 1)?;
        let [end, place_low, place_high, line] = card.page(page + 2)?;
        let time = u16::from_le_bytes([low, high]);
        let sequence = u32::from_le_bytes([first, second, third, 0]);
        let at = Time::of_minutes(time >> 5).map(|time| Moment { date: expires.plus(-i32::from(day)), time });
        Some(Self {
            kind: time & 0x1F,
            sequence: sequence as u8 & 0x7F,
            end: (end, (sequence >> 7) as u16 & 0x7FF),
            active,
            at,
            place: u16::from_le_bytes([place_low, place_high]),
            line,
        })
        .filter(|entry| entry.sequence != 0)
    }

    fn valid_until(&self, is_pass: bool, expires: Date) -> Option<Moment> {
        if self.kind != RIDE {
            None
        } else if is_pass {
            let (days, minutes) = self.end;
            Some(Moment { date: expires.plus(-i32::from(days)), time: Time::of_minutes(minutes)? })
        } else {
            Some(self.at?.plus((TICKET_MINUTES - i64::from(self.active)) * 60))
        }
    }

    fn seen(&self) -> Use {
        let kind = match self.line {
            0 => UseKind::Purchase,
            1 => UseKind::Train,
            2 => UseKind::Bus,
            line => UseKind::Other(line),
        };
        Use { kind, at: self.at, place: self.place }
    }
}

impl Ventra {
    pub fn new(card: &Card) -> Option<Self> {
        let [first, second, third, low] = card.page(4)?;
        let [high, _, product, _] = card.page(5)?;
        let [zeros @ .., _] = card.page(6)?;
        if [first, second, third] != [0x0A, 0x04, 0x00] || zeros != [0; 3] {
            return None;
        }
        let product = match product {
            0x02 | 0x1F => Product::Single,
            0x03 | 0x3F => Product::OneDay,
            0x04 => Product::ThreeDays,
            code => Product::Other(code),
        };
        let date = u16::from_le_bytes([low, high]);
        let expires = Date::new(2000 + (date >> 9), (date >> 5) as u8 & 0x0F, date as u8 & 0x1F)?;
        let entries = [8, 12].map(|page| Entry::new(card, page, expires));
        let sequence = |entry: &Option<Entry>| entry.as_ref().map_or(0, |entry| entry.sequence);
        let [a, b] = &entries;
        let (last, before) = if sequence(b) > sequence(a) { (b, a) } else { (a, b) };
        // A sale after a ride leaves the end of the ride as it was.
        let is_pass = product != Product::Single;
        let end = |entry: &Option<Entry>| entry.as_ref()?.valid_until(is_pass, expires);
        let midnight = Time { hour: 0, minute: 0, second: 0 };
        let [machine_low, machine_high, ..] = card.page(7)?;
        Some(Self {
            product,
            expires,
            valid_until: end(last).or_else(|| end(before)).unwrap_or(Moment { date: expires, time: midnight }),
            machine: u16::from_le_bytes([machine_low, machine_high]),
            count: sequence(last),
            uses: [last, before].map(|entry| entry.as_ref().map(Entry::seen)),
            punched: card.page(3)?[0],
        })
    }

    /// How the ticket is at this time, in Chicago.
    pub fn state(&self, now: Moment) -> State {
        let is_over = now.date >= self.expires || now > self.valid_until;
        match (self.product, self.punched) {
            _ if is_over => State::Expired,
            (Product::Single, 0x02 | 0x06) => State::Active,
            (Product::Single, 0x0E | 0x7E) => State::Used,
            (Product::Single, 1..) => State::Unknown,
            _ if self.count > 1 => State::Active,
            _ => State::New,
        }
    }

    /// None is for a pass, which has no number of rides, and for a ticket that is not known to have some.
    pub fn rides_left(&self, now: Moment) -> Option<u8> {
        match (self.product, self.state(now), self.punched) {
            (Product::Single, State::Expired | State::Used, _) => Some(0),
            (Product::Single, _, 0x00) => Some(3),
            (Product::Single, _, 0x02) => Some(2),
            (Product::Single, _, 0x06) => Some(1),
            _ => None,
        }
    }
}
