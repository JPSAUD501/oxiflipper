// SPDX-License-Identifier: GPL-3.0-only

//! The bits that make a page stay as it is for ever, and what a write does to the pages where bits only ever get set.

use crate::{Card, Model, Page};

/// The first lock bits are in the last two bytes of this page, one for each page up to 15.
const FIRST_LOCKS: u16 = 2;
/// Whatever is set here stays, too. An NTAG has in it what it holds.
const ONE_TIME: u16 = 3;

/// Whether these models have the lock bits that came first, with four pages for each. NXP gives them for the Ultralight C
/// and the NTAG203.
const fn is_early(model: Model) -> bool {
    matches!(model, Model::UltralightC | Model::Ntag203)
}

/// Which bit of the late locks a page has. `flat` is its place when the sectors are one after the other.
fn late_bit(model: Model, page: u16, flat: u16) -> Option<u16> {
    if is_early(model) {
        return match page {
            16..=27 => Some(1 + (page - 16) / 4),
            28..=39 => Some(5 + (page - 28) / 4),
            41..=47 => Some((page - 41).min(3) + 12),
            _ => None,
        };
    }
    let pages = match model {
        Model::Ultralight21 | Model::Ntag213 => 2,
        Model::NtagI2c2k | Model::NtagI2cPlus2k => 32,
        _ => 16,
    };
    let is_user = model.user_pages().iter().any(|pages| pages.contains(&page));
    (is_user && page >= 16).then(|| (flat - 16) / pages)
}

impl Card {
    pub(crate) fn is_locked(&self, page: u16, flat: u16) -> bool {
        let locks =
            |at: u16, first: usize| self.page(at).map_or(0, |it| u16::from_le_bytes([it[first], it[first + 1]]));
        match flat {
            3..16 => locks(FIRST_LOCKS, 2) >> flat & 1 != 0,
            _ => match (self.model.late_locks(), late_bit(self.model, page, flat)) {
                (Some(at), Some(bit)) => locks(at, 0).checked_shr(bit.into()).unwrap_or_default() & 1 != 0,
                _ => false,
            },
        }
    }

    /// What is on a page after a reader wrote this to it.
    pub(crate) fn after_write(&self, page: u16, old: Page, new: Page) -> Page {
        let set = |fixed: Page| {
            let mut after = old;
            after.iter_mut().zip(new).zip(fixed).for_each(|((after, new), fixed)| *after |= new & !fixed);
            after
        };
        match page {
            // Some bits keep others from being set any more.
            FIRST_LOCKS => {
                let [.., low, _] = old;
                let mut fixed = 0;
                for (bit, pages) in [(0, 0x0008), (1, 0x03F0), (2, 0xFC00)] {
                    fixed |= if low >> bit & 1 != 0 { pages } else { 0 };
                }
                let [low, high] = u16::to_le_bytes(fixed);
                set([0xFF, 0xFF, low, high])
            }
            ONE_TIME => set([0; 4]),
            _ if self.model.late_locks() == Some(page) => {
                let [low, high, blocks, _] = old;
                if is_early(self.model) {
                    let first = if low & 1 != 0 { 0x0E } else { 0 };
                    let second = if low & 0x10 != 0 { 0xE0 } else { 0 };
                    return set([first | second, high << 4, 0xFF, 0xFF]);
                }
                let fixed = (0..8).filter(|bit| blocks >> bit & 1 != 0).fold(0, |fixed, bit| fixed | 3 << (2 * bit));
                let [low, high] = u16::to_le_bytes(fixed);
                set([low, high, 0, 0xFF])
            }
            _ => new,
        }
    }
}
