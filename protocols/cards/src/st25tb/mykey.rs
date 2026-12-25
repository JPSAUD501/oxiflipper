// SPDX-License-Identifier: GPL-3.0-only

//! MyKey, the token of COGES for vending machines, as Momentum's `mykey.c` reads it.

use oxiflipper_st25tb::{Memory, Model, Place};

use crate::bits::decimal;
use crate::{Currency, Date, Money};

#[derive(Clone, Copy, Debug)]
pub enum MyKey<'a> {
    /// A machine made it useless, and there is nothing more to read.
    Broken,
    Works(Works<'a>),
}

#[derive(Clone, Copy, Debug)]
pub struct Works<'a> {
    pub serial: u32,
    pub made: Date,
    /// Nobody sold it so far, so it has no money and no history.
    pub is_blank: bool,
    /// Its seller may have bound it to their machines.
    pub may_be_locked: bool,
    memory: &'a Memory,
}

/// A change of the money, and what there was after it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Entry {
    pub date: Option<Date>,
    pub credit: Money,
}

const NOTHING: [u8; 4] = [0xFF; 4];
const HISTORY: u8 = 0x34;
const ENTRIES: u8 = 8;

impl<'a> MyKey<'a> {
    pub fn new(memory: &'a Memory) -> Option<Self> {
        let block = |number| memory.get(Place::Block(number));
        if !matches!(memory.model, Model::St25tb04k | Model::Srix4k)
            || (0..5).any(|number| block(number) != Some(NOTHING))
            || memory.get(Place::System) != Some([0xFF, 0xFF, 0xFF, 0xFE])
        {
            return None;
        }
        let [day, month, year, _] = block(8)?;
        let year = decimal(year).filter(|year| *year != 0)?;
        let made = Date::new(2000 + u16::from(year), decimal(month)?, decimal(day)?)?;
        if block(6)? == [0; 4] {
            return Some(Self::Broken);
        }
        Some(Self::Works(Works {
            serial: u32::from_be_bytes(block(7)?),
            made,
            is_blank: block(0x18)? == [0x8F, 0xCD, 0x0F, 0x48] && block(0x19)? == [0xC0, 0x82, 0x00, 0x07],
            may_be_locked: block(5)?[3] == 0x7F,
            memory,
        }))
    }
}

impl Works<'_> {
    /// How often it was used.
    pub fn count(&self) -> Option<u32> {
        let [_, high, middle, low] = self.block(0x12).filter(|_| !self.is_blank)?;
        Some(u32::from_be_bytes([0, high, middle, low]))
    }

    /// The money that is on it now.
    pub fn credit(&self) -> Option<Money> {
        self.history().next().map(|last| last.credit)
    }

    /// With the last change first.
    pub fn history(&self) -> impl Iterator<Item = Entry> {
        let start = self.start_of_history();
        let numbers = start.into_iter().flat_map(|start| (1..=ENTRIES).rev().map(move |at| (start + at) % ENTRIES));
        numbers.map_while(|number| {
            let entry = u32::from_be_bytes(self.block(HISTORY + number).filter(|bytes| *bytes != NOTHING)?);
            let date = Date::new(2000 + (entry >> 16 & 0x7F) as u16, (entry >> 23) as u8 & 0x0F, (entry >> 27) as u8);
            Some(Entry { date, credit: Currency::Euro.of((entry & 0xFFFF) as i32) })
        })
    }

    /// The oldest entry, which is hidden with the serial number.
    fn start_of_history(&self) -> Option<u8> {
        let bytes = self.block(0x3C).filter(|bytes| *bytes != NOTHING && !self.is_blank)?;
        let start = u32::from_le_bytes(bytes) ^ u32::from_le_bytes(self.block(7)?);
        Some((start >> 28 & 0b011 | start >> 18 & 0b100) as u8)
    }

    fn block(&self, number: u8) -> Option<[u8; 4]> {
        self.memory.get(Place::Block(number))
    }
}
