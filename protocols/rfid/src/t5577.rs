// SPDX-License-Identifier: GPL-3.0-only

//! Writing to a T5577, the blank that takes every protocol.
//!
//! The chip hears nothing but gaps in the field. The time between two of them is a bit. The lengths and the numbers of
//! the first block are those of upstream (`lib/lfrfid/tools/t5577.c`), which has the latter from Proxmark3.

use oxiflipper_signal::{Level, Pulse};

use crate::code::Line;
use crate::{CYCLE, Card, Protocol};

const BLOCKS: usize = 8;
/// The block with the password. It is one like the others when the card has none.
const PASSWORD: usize = 7;

const HAS_TERMINATOR: u32 = 1 << 3;
const HAS_PASSWORD: u32 = 1 << 4;
const PSK1: u32 = 0x1000;
const FSK2A: u32 = 0x7000;
const MANCHESTER: u32 = 0x8000;
const BIPHASE: u32 = 0x1_0000;
const DIPHASE: u32 = 0x1_8000;
/// Keri uses this mode of the chip, which also wants a certain key in the highest bits.
const EXTENDED: u32 = 0x6002_0000;

/// What a blank keeps to be a card: how it sends, and then the bits.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Image {
    blocks: [u32; BLOCKS],
    count: u8,
}

/// The password that a card has, or None for one that anybody can write. The card never shows it, and ignores a write
/// with the wrong one.
pub type Password = Option<u32>;

impl Card {
    /// None for a card that no reader would hear.
    pub fn t5577(&self) -> Option<Image> {
        self.as_heard()?;
        let code = self.code();
        let count = self.round() / 32;
        let mut blocks = [0; BLOCKS];
        blocks[0] = self.config() | u32::from(count) << 5;
        for (index, block) in blocks[1..=count.into()].iter_mut().enumerate() {
            *block = code.word(index);
        }
        Some(Image { blocks, count: count + 1 })
    }

    fn config(&self) -> u32 {
        let line = self.protocol().shape().line;
        let modulation = match line {
            Line::Manchester { .. } => MANCHESTER,
            Line::Biphase { split: true, .. } => BIPHASE,
            Line::Biphase { split: false, .. } => DIPHASE,
            Line::Fsk { .. } => FSK2A,
            Line::Psk => PSK1,
            Line::Direct { .. } => 0,
        };
        let cycles = line.cycles();
        let rate = match (self.protocol(), cycles) {
            (Protocol::Keri, _) => return modulation | EXTENDED | (cycles / 2 - 1) << 18,
            (_, 16) => 1,
            (_, 32) => 2,
            (_, 40) => 3,
            (_, 50) => 4,
            _ => 5,
        };
        let has_terminator = matches!(self.protocol(), Protocol::Noralsy | Protocol::InstaFob);
        modulation | rate << 18 | if has_terminator { HAS_TERMINATOR } else { 0 }
    }
}

impl Image {
    /// The blocks from the first one, which says how the card sends.
    pub fn blocks(&self) -> &[u32] {
        &self.blocks[..self.count.into()]
    }

    /// Writes all of it. `old` is the password that the card has now, and `new` the one that it gets.
    ///
    /// The first block comes last. So a card that is taken away too early never asks for a password that was not written
    /// yet, which nobody would know. Upstream starts with it.
    ///
    /// None when the card needs all of its blocks and so has no place for a password: it would send it to everybody.
    pub fn write(&self, old: Password, new: Password) -> Option<Write> {
        let is_full = self.blocks().len() > PASSWORD;
        if is_full && new.is_some() {
            return None;
        }
        // What block 7 has at the end. The chip knows no other password than what is there.
        let last = new.unwrap_or(self.blocks[PASSWORD]);
        let mut write = Write::EMPTY;
        for (at, data) in (1..PASSWORD).zip(self.blocks().iter().skip(1)) {
            write.push(at, *data, old);
        }
        if is_full || old != new {
            write.push(PASSWORD, last, old);
        }
        let config = self.blocks[0] | if new.is_some() { HAS_PASSWORD } else { 0 };
        write.push(0, config, old.map(|_| last));
        Some(write)
    }
}

/// Takes the password from a card and leaves it as an EM4100 with whatever bits it has, as upstream does.
///
/// Block 7 becomes zero first, and that is the password for the rest. So a card that is taken away in between has the
/// first of the [`PASSWORDS`].
pub fn unlock(password: u32) -> Write {
    const EM4100: u32 = 0x0014_8040;

    let mut write = Write::EMPTY;
    write.push(PASSWORD, 0, Some(password));
    write.push(0, EM4100, Some(0));
    write
}

/// How long the field is off before the next password is tried, in milliseconds.
pub const BETWEEN: u32 = 8;

/// A write, as the times for which the field is on (high) and off (low). The field is on after it too.
#[derive(Clone, Debug)]
pub struct Write {
    steps: [Step; BLOCKS],
    count: u8,
    step: u8,
    /// Each is a time with the field on and the gap that ends it.
    pair: u8,
    is_gap: bool,
}

#[derive(Clone, Copy, Debug)]
struct Step {
    at: u8,
    data: u32,
    password: Password,
}

// All in cycles.
const WAIT: u32 = 400;
/// The chip needs 700 to keep a block.
const KEEP: u32 = 700 + WAIT;
const START: u32 = 30;
const GAP: u32 = 18;
const ZERO: u32 = 24;
const ONE: u32 = 56;

impl Write {
    const EMPTY: Self =
        Self { steps: [Step { at: 0, data: 0, password: None }; BLOCKS], count: 0, step: 0, pair: 0, is_gap: false };

    fn push(&mut self, at: usize, data: u32, password: Password) {
        if let Some(step) = self.steps.get_mut(usize::from(self.count)) {
            *step = Step { at: at as u8, data, password };
            self.count += 1;
        }
    }

    fn step(&self) -> Option<&Step> {
        self.steps[..self.count.into()].get(usize::from(self.step))
    }

    /// After each block and once more at the end the chip is told to start again, which is a command of two bits.
    fn pair(&self) -> Option<(u32, u32)> {
        const RESET: [(u32, u32); 2] = [(ONE, GAP), (ZERO, GAP)];

        let Some(step) = self.step() else { return RESET.get(usize::from(self.pair)).copied() };
        let (bits, count) = step.command();
        let is_last = self.step + 1 == self.count;
        Some(match self.pair {
            0 => (WAIT, START),
            at if at <= count => (if bits >> (count - at) & 1 == 1 { ONE } else { ZERO }, GAP),
            at if at == count + 1 => (KEEP, START),
            at if at == count + 2 => RESET[0],
            _ if is_last => (ZERO, GAP + START),
            _ => RESET[1],
        })
    }

    fn advance(&mut self) {
        self.pair += 1;
        if self.step().is_some_and(|step| self.pair > step.command().1 + 3) {
            self.pair = 0;
            self.step += 1;
        }
    }
}

impl Step {
    /// The bits of the command, and how many they are.
    fn command(&self) -> (u128, u8) {
        // The first two say that it is a write to the first page. The zero before the data leaves the block open for the
        // next write: a one would close it forever.
        let tail = u128::from(self.data) << 3 | u128::from(self.at);
        match self.password {
            None => (0b10 << 36 | tail, 38),
            Some(password) => (0b10 << 68 | u128::from(password) << 36 | tail, 70),
        }
    }
}

impl Iterator for Write {
    type Item = Pulse;

    fn next(&mut self) -> Option<Pulse> {
        let (on, off) = self.pair()?;
        let pulse = if self.is_gap {
            self.advance();
            Pulse::low(off * CYCLE)
        } else {
            Pulse::high(on * CYCLE)
        };
        self.is_gap = pulse.level() == Level::High;
        Some(pulse)
    }
}

/// Passwords that card copiers and readers are known to use, to try on a card whose password nobody knows. They are those
/// of Momentum (`applications/main/lfrfid/lfrfid.c`).
#[rustfmt::skip]
pub const PASSWORDS: [u32; 127] = [
    0x0000_0000, 0x0000_0001, 0x0000_0002, 0x0000_000A, 0x0000_000B, 0x0001_2323, 0x000D_8787, 0x0043_4343,
    0x0101_0101, 0x0102_0304, 0x0123_4567, 0x0203_0405, 0x0304_0506, 0x0405_0607, 0x0506_0708, 0x05D7_3B9F,
    0x0607_0809, 0x0708_090A, 0x07CE_E75D, 0x07D7_BB0B, 0x0809_0A0B, 0x090A_0B0C, 0x0A0B_0C0D, 0x0B0C_0D0E,
    0x0C0D_0E0F, 0x0CB7_E7FC, 0x1000_0000, 0x1004_1004, 0x1010_1010, 0x1111_1111, 0x1111_2222, 0x1122_3344,
    0x1212_1212, 0x121A_D038, 0x1234_1234, 0x1234_4321, 0x1234_5678, 0x1234_ABCD, 0x126C_248A, 0x1313_1313,
    0x1972_1972, 0x1992_0427, 0x1C0B_5848, 0x2000_0000, 0x2000_2000, 0x2020_6666, 0x2222_2222, 0x2233_4455,
    0x2718_2818, 0x3000_0000, 0x3141_5926, 0x3141_59E0, 0x3333_3333, 0x3344_5566, 0x4000_0000, 0x4444_4444,
    0x444E_4752, 0x4455_6677, 0x44B4_4CAE, 0x4E45_7854, 0x4F27_1149, 0x5000_0000, 0x5041_5353, 0x5052_0901,
    0x5052_4F58, 0x5124_3648, 0x5469_616E, 0x5555_5555, 0x5566_7788, 0x55AA_55AA, 0x575F_4F4B, 0x5772_1566,
    0x6000_0000, 0x6585_7569, 0x6666_6666, 0x6677_8899, 0x6931_4718, 0x6969_6969, 0x7000_0000, 0x7686_962A,
    0x7777_7777, 0x7788_99AA, 0x7854_794A, 0x8000_0000, 0x8765_4321, 0x8866_1858, 0x8888_8888, 0x8899_AABB,
    0x89A6_9E60, 0x9000_0000, 0x932D_9963, 0x93C4_67E3, 0x9636_EF8F, 0x9999_9999, 0x99AA_BBCC, 0x9E37_79B9,
    0xA000_0000, 0xA0A1_A2A3, 0xA5B4_C3D2, 0xAA55_AA55, 0xAA55_BBBB, 0xAAAA_AAAA, 0xAABB_CCDD, 0xABCD_1234,
    0xB000_0000, 0xB0B1_B2B3, 0xB5F4_4686, 0xBBBB_BBBB, 0xBBCC_DDEE, 0xC000_0000, 0xC0F5_009A, 0xC6EF_3720,
    0xCCCC_CCCC, 0xCCDD_EEFF, 0xD000_0000, 0xDDDD_DDDD, 0xDEAD_C0DE, 0xE000_0000, 0xE420_4998, 0xE992_0427,
    0xEEEE_EEEE, 0xF000_0000, 0xF1EA_5EED, 0xF9DC_EBA0, 0xFABA_DA11, 0xFEED_BEEF, 0xFFFF_FFFF,
];
