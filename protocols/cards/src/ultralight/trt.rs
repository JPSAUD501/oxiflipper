// SPDX-License-Identifier: GPL-3.0-only

//! The ticket for one ride of Tianjin Rail Transit, in China. Torron worked it out for Momentum's `trt.c`.

use oxiflipper_ultralight::Card;

use crate::bits::bits;
use crate::{Currency, Date, Moment, Money, Time};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Trt {
    pub balance: Money,
    pub sold: Moment,
}

/// Where the last sale can be, and what is there when it is.
const SALES: [u16; 2] = [0x0C, 0x0E];
const IS_LAST: u8 = 0x02;

impl Trt {
    pub fn new(card: &Card) -> Option<Self> {
        let sale = SALES.into_iter().find(|page| card.page(*page).is_some_and(|page| page[0] == IS_LAST))?;
        // The ticket has the time twice, and the copy lacks the year.
        let copy = bits(&card.page(sale - 1)?, 3, 20);
        let sold = bits(&card.page(9)?, 0, 27);
        if copy == 0 || copy != sold & 0xF_FFFF {
            return None;
        }
        let part = |shift: u32, count: u32| (sold >> shift) as u8 & ((1 << count) - 1);
        let [.., high, low] = card.page(8)?;
        Some(Self {
            balance: Currency::Yuan.of(u16::from_be_bytes([high, low]).into()),
            sold: Moment {
                date: Date::new(2000 + u16::from(part(20, 7)), part(16, 4), part(11, 5))?,
                time: Time::new(part(6, 5), part(0, 6), 0)?,
            },
        })
    }
}
