// SPDX-License-Identifier: GPL-3.0-only

//! The head of a toothbrush of Philips Sonicare, which is an NTAG213. Cyrill Künzi found out what is on it, and Sil333033
//! wrote Momentum's `sonicare.c`.

use oxiflipper_ultralight::Card;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Sonicare {
    pub color: Color,
    /// How long somebody brushed with it.
    pub seconds: u16,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Color {
    White,
    /// Nobody read a black one so far, so what it says is not known.
    Other(u8),
}

/// The address in its message, from the last byte of page 5 on.
const ADDRESS: &[u8] = b"philips.com/nfcbrushheadtap";

impl Sonicare {
    pub fn new(card: &Card) -> Option<Self> {
        let byte = |at: usize| Some(card.page((at / 4) as u16)?[at % 4]);
        if !ADDRESS.iter().enumerate().all(|(at, letter)| byte(5 * 4 + 3 + at) == Some(*letter)) {
            return None;
        }
        let color = match card.page(34)?[0] {
            0x30 => Color::White,
            code => Color::Other(code),
        };
        let [low, high, ..] = card.page(36)?;
        Some(Self { color, seconds: u16::from_le_bytes([low, high]) })
    }
}
