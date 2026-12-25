// SPDX-License-Identifier: GPL-3.0-only

//! Octopus, of Hong Kong. Torron read it for Metroflip's `suica.c`.

use oxiflipper_felica::Card;

use crate::{Currency, Money};

pub const SYSTEM: u16 = 0x8008;
pub const SERVICE: u16 = 0x0117;

/// The card has its balance with what it may owe on top, and that depends on when it was issued. The card does not say it,
/// so there are two, and the person knows which one is theirs.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Octopus {
    /// For a card from before October 2017, which may owe 35 dollars.
    pub balance_before_2017: Money,
    /// For one that is newer, which may owe 50.
    pub balance_since_2017: Money,
}

impl Octopus {
    pub fn new(card: &Card) -> Option<Self> {
        let system = card.systems().find(|system| system.code == SYSTEM)?;
        let block = system.blocks().find(|block| block.service == SERVICE)?;
        // In units of ten cents.
        let stored = i32::from(u16::from_be_bytes([block.data[2], block.data[3]])) * 10;
        Some(Self {
            balance_before_2017: Currency::HongKongDollar.of(stored - 35_00),
            balance_since_2017: Currency::HongKongDollar.of(stored - 50_00),
        })
    }
}
