// SPDX-License-Identifier: GPL-3.0-only

//! The commands of NXP, from its datasheets. Momentum gives B5 the name of BB, and has neither of them.

use oxiflipper_nfc::Frame;

use crate::{Condition, NXP, Password};

pub(crate) const INVENTORY_READ: u8 = 0xA0;
pub(crate) const SET_EAS: u8 = 0xA2;
pub(crate) const RESET_EAS: u8 = 0xA3;
pub(crate) const LOCK_EAS: u8 = 0xA4;
pub(crate) const EAS_ALARM: u8 = 0xA5;
pub(crate) const PROTECT_EAS_AFI: u8 = 0xA6;
pub(crate) const WRITE_EAS_ID: u8 = 0xA7;
pub(crate) const INFO: u8 = 0xAB;
pub(crate) const INVENTORY_PAGE_READ: u8 = 0xB0;
pub(crate) const RANDOM: u8 = 0xB2;
pub(crate) const SET_PASSWORD: u8 = 0xB3;
pub(crate) const WRITE_PASSWORD: u8 = 0xB4;
pub(crate) const LOCK_PASSWORD: u8 = 0xB5;
pub(crate) const PROTECT_PAGE: u8 = 0xB6;
pub(crate) const LOCK_PAGE_CONDITION: u8 = 0xB7;
pub(crate) const BLOCK_PROTECTION: u8 = 0xB8;
pub(crate) const DESTROY: u8 = 0xB9;
pub(crate) const ENABLE_PRIVACY: u8 = 0xBA;
pub(crate) const BOTH_PASSWORDS: u8 = 0xBB;
pub(crate) const STAY_QUIET_PERSISTENT: u8 = 0xBC;
pub(crate) const SIGNATURE: u8 = 0xBD;

/// The bits of the locks that a SLIX2 tells.
pub(crate) const AFI_LOCKED: u8 = 0x01;
pub(crate) const EAS_LOCKED: u8 = 0x02;
pub(crate) const DSFID_LOCKED: u8 = 0x04;
pub(crate) const CONDITION_LOCKED: u8 = 0x08;

/// What a tag sends to the gate of a shop.
pub(crate) const ALARM: [u8; 32] = [
    0x2F, 0xB3, 0x62, 0x70, 0xD5, 0xA7, 0x90, 0x7F, 0xE8, 0xB1, 0x80, 0x38, 0xD2, 0x81, 0x49, 0x76, 0x82, 0xDA, 0x9A,
    0x86, 0x6F, 0xAF, 0x8B, 0xB0, 0xF1, 0x9C, 0xD1, 0x12, 0xA5, 0x72, 0x37, 0xEF,
];

/// Hides a password behind a random number of the tag, or gets it back. On the air its last byte comes first.
pub(crate) fn hide(password: [u8; 4], random: [u8; 2]) -> [u8; 4] {
    let [a, b, c, d] = password;
    let [low, high] = random;
    [d ^ low, c ^ high, b ^ low, a ^ high]
}

pub(crate) fn reveal(hidden: [u8; 4], random: [u8; 2]) -> [u8; 4] {
    let [d, c, b, a] = hidden;
    let [low, high] = random;
    [a ^ high, b ^ low, c ^ high, d ^ low]
}

/// Starts a question to every tag, for one that does not say its number.
pub(crate) fn ask_all(question: &mut Frame, command: u8) {
    question.extend(&[0x02, command, NXP]);
}

/// What a tag can be told to do, for [`Orders`](oxiflipper_iso15693::Orders). Some need a password first, which
/// [`Knowing`](crate::Knowing) gives.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Order {
    /// Whether the gate of a shop rings.
    SetEas(bool),
    WriteEasId([u8; 2]),
    /// From then on, only who knows the new one gets in.
    WritePassword(Password, [u8; 4]),
    /// Only a SLIX2 has these.
    Protect {
        pointer: u8,
        condition: Condition,
    },
}

impl From<Order> for oxiflipper_iso15693::Order {
    fn from(wanted: Order) -> Self {
        let order = |command, parameters: &[u8]| Self::new(command, Some(NXP), parameters);
        match wanted {
            Order::SetEas(true) => order(SET_EAS, &[]),
            Order::SetEas(false) => order(RESET_EAS, &[]),
            Order::WriteEasId(id) => order(WRITE_EAS_ID, &id),
            Order::WritePassword(password, [a, b, c, d]) => order(WRITE_PASSWORD, &[password.id(), d, c, b, a]),
            Order::Protect { pointer, condition } => order(PROTECT_PAGE, &[pointer, condition.0]),
        }
    }
}
