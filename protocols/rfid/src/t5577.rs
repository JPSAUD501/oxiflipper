// SPDX-License-Identifier: GPL-3.0-only

//! Writing to a T5577, the blank that takes every protocol.
//!
//! The chip hears nothing but gaps in the field. The time between two of them is a bit. The lengths and the numbers of
//! the first block are those of upstream (`lib/lfrfid/tools/t5577.c`), which has the latter from Proxmark3.

use oxiflipper_signal::{Level, Pulse};

use crate::code::Line;
use crate::decoder::Bits;
use crate::register::Register;
use crate::{CYCLE, Card, Protocol};

const BLOCKS: usize = 8;
/// The block with the password. It is one like the others when the card has none.
const PASSWORD: usize = 7;

/// Each block once, and that one twice.
const STEPS: usize = BLOCKS + 1;

const HAS_PASSWORD: u32 = 1 << 4;
const HAS_TERMINATOR: u32 = 1 << 3;

/// How a chip sends, which is what its first block says. The password is not here, because it has to come together with
/// the block that holds it: see [`Image::write`].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Config {
    pub modulation: Modulation,
    pub rate: Rate,
    pub carrier: PskCarrier,
    /// Sends nothing until it is given its password.
    pub waits_for_password: bool,
    /// Marks where the code starts with pulses that are no bits.
    pub has_terminator: bool,
    /// Waits a little after the field is there.
    pub starts_late: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub enum Modulation {
    Direct,
    Psk1,
    Psk2,
    Psk3,
    Fsk1,
    Fsk2,
    Fsk1a,
    Fsk2a,
    Manchester,
    Biphase = 0x10,
    /// Biphase with all bits turned around.
    Diphase = 0x18,
}

/// How many cycles a bit takes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Rate {
    Rf8,
    Rf16,
    Rf32,
    Rf40,
    Rf50,
    Rf64,
    Rf100,
    Rf128,
    /// Any even number from 2 to 128. The chip has a mode of its own for it, which Keri uses.
    Extended(u8),
}

/// How many cycles a wave takes whose phase tells the bits.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub enum PskCarrier {
    Rf2,
    Rf4,
    Rf8,
}

impl Config {
    pub const fn new(modulation: Modulation, rate: Rate) -> Self {
        let carrier = PskCarrier::Rf2;
        Self { modulation, rate, carrier, waits_for_password: false, has_terminator: false, starts_late: false }
    }

    const fn block(self, count: u8) -> Option<u32> {
        /// The mode, and the key in the highest bits without which the chip does not take it.
        const EXTENDED: u32 = 0x6002_0000;

        let rate = match self.rate {
            Rate::Rf8 => 0,
            Rate::Rf16 => 1,
            Rate::Rf32 => 2,
            Rate::Rf40 => 3,
            Rate::Rf50 => 4,
            Rate::Rf64 => 5,
            Rate::Rf100 => 6,
            Rate::Rf128 => 7,
            Rate::Extended(cycles) if cycles >= 2 && cycles <= 128 && cycles % 2 == 0 => cycles as u32 / 2 - 1,
            Rate::Extended(_) => return None,
        };
        let mode = if matches!(self.rate, Rate::Extended(_)) { EXTENDED } else { 0 };
        Some(
            mode | rate << 18
                | (self.modulation as u32) << 12
                | (self.carrier as u32) << 10
                | (self.waits_for_password as u32) << 9
                | (count as u32) << 5
                | if self.has_terminator { HAS_TERMINATOR } else { 0 }
                | self.starts_late as u32,
        )
    }
}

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
        self.as_written()?;
        let code = self.corrected().code();
        let data: [u32; PASSWORD] = core::array::from_fn(|index| code.word(index));
        Image::new(self.config(), &data[..usize::from(self.round() / 32)])
    }

    fn config(&self) -> Config {
        let line = self.protocol().shape().line;
        let modulation = match line {
            Line::Manchester { .. } => Modulation::Manchester,
            Line::Biphase { split: true, .. } => Modulation::Biphase,
            Line::Biphase { split: false, .. } => Modulation::Diphase,
            Line::Fsk { .. } => Modulation::Fsk2a,
            Line::Psk => Modulation::Psk1,
            Line::Direct { .. } => Modulation::Direct,
        };
        let rate = match (self.protocol(), line.cycles()) {
            (Protocol::Keri, cycles) => Rate::Extended(cycles as u8),
            (_, 16) => Rate::Rf16,
            (_, 32) => Rate::Rf32,
            (_, 40) => Rate::Rf40,
            (_, 50) => Rate::Rf50,
            _ => Rate::Rf64,
        };
        let has_terminator = matches!(self.protocol(), Protocol::Noralsy | Protocol::InstaFob);
        Config { has_terminator, ..Config::new(modulation, rate) }
    }
}

impl Image {
    /// A chip that sends these blocks, whoever understands them. None for more than seven of them, for none, and for a
    /// rate that the chip does not have.
    pub fn new(config: Config, data: &[u32]) -> Option<Self> {
        let mut blocks = [0; BLOCKS];
        blocks.get_mut(1..=data.len())?.copy_from_slice(data);
        let count = data.len() as u8;
        blocks[0] = config.block(count)?;
        (count > 0).then_some(Self { blocks, count: count + 1 })
    }

    /// The [`blocks`](Self::blocks) of an image, as they are. None when the first one does not say how many come after it,
    /// or asks for a password.
    pub fn of_blocks(blocks: &[u32]) -> Option<Self> {
        let (first, data) = blocks.split_first()?;
        let is_whole = (first >> 5 & 7) as usize == data.len() && first & HAS_PASSWORD == 0 && !data.is_empty();
        let mut image = Self { blocks: [0; BLOCKS], count: blocks.len() as u8 };
        image.blocks.get_mut(..blocks.len())?.copy_from_slice(blocks);
        is_whole.then_some(image)
    }

    /// The blocks from the first one, which says how the card sends.
    pub fn blocks(&self) -> &[u32] {
        &self.blocks[..self.count.into()]
    }

    /// Whether it marks where its code starts.
    pub(crate) fn has_mark(&self) -> bool {
        self.blocks[0] & HAS_TERMINATOR != 0
    }

    /// Writes all of it. `old` is the password that the card has now, and `new` the one that it gets.
    ///
    /// The chip does not say whether it took a block, so some may be lost. Then the same write is done again, with the same
    /// `old`. First the card gets the password that it should have, and then all the rest is written with that one, so
    /// each command is either right for the card as the last try left it or ignored. It rests on the data sheet of the
    /// ATA5577C (table 5-1): a write is 38 bits for a chip without a password and 70 for one with it, and the 38 bits are
    /// a read for the latter.
    ///
    /// Two things nobody can make good. A first password that is lost while block 0 is not leaves a card that asks for
    /// what block 7 had before. So it is sent twice, and a new blank most likely has zero there, which [`unlock`] takes
    /// away. And a card that leaves the field while its chip changes block 7 may keep neither password.
    ///
    /// A new block 0 is taken to count from the next command on, because the chip starts again after each block. No chip
    /// was asked. If one waits until the field was off, a try that sets or takes away a password does only half of it, and
    /// one that also loses a block needs a third.
    ///
    /// None when the card needs all of its blocks and so has no place for a password: it would send it to everybody.
    pub fn write(&self, old: Password, new: Password) -> Option<Write> {
        let is_full = self.blocks().len() > PASSWORD;
        if is_full && new.is_some() {
            return None;
        }
        let mut write = Write::EMPTY;
        let config = self.blocks[0] | if new.is_some() { HAS_PASSWORD } else { 0 };
        match (old, new) {
            (None, Some(password)) => {
                write.push(PASSWORD, password, None);
                write.push(PASSWORD, password, None);
                write.push(0, config, None);
            }
            (Some(old), Some(password)) if old != password => {
                write.push(PASSWORD, password, Some(old));
                write.push(0, config, new);
            }
            _ => write.push(0, config, old),
        }
        for (at, data) in (1..).zip(self.blocks().iter().skip(1)) {
            write.push(at, *data, new);
        }
        if old.is_some() && new.is_none() && !is_full {
            write.push(PASSWORD, 0, None);
        }
        Some(write)
    }

    /// Puts block 0 back on a card that was [opened](open), and with it the password that block 7 still has.
    pub fn close(&self) -> Write {
        let mut write = Write::EMPTY;
        write.push(0, self.blocks[0] | HAS_PASSWORD, None);
        write
    }
}

/// Makes a card with this password one that anybody can write, and an EM4100 until [`Image::close`]. It changes block 0
/// and nothing else, and one with another password takes nothing.
pub fn open(password: u32) -> Write {
    let mut write = Write::EMPTY;
    write.push(0, EM4100, Some(password));
    write
}

/// Takes the password from a card and leaves it as an EM4100 with whatever bits it has, as upstream does.
///
/// Block 7 becomes zero first, and that is the password for the rest. So a card that is taken away in between has the
/// first of the [`PASSWORDS`].
pub fn unlock(password: u32) -> Write {
    let mut write = Write::EMPTY;
    write.push(PASSWORD, 0, Some(password));
    write.push(0, EM4100, Some(0));
    write
}

/// The first block of a card that was [unlocked](unlock).
const EM4100: u32 = 0x0014_8040;

/// Asks a T5577 for its first block, without a password.
///
/// That is a command of six bits, and none that writes has so few, so it changes nothing on any chip. One that has no
/// password sends that block again and again until the field is off, which [`Open`] hears. One that has a password goes on
/// with its card, as it does after every command that it does not take (data sheet of the ATA5577C, 4.11.2 and 5). To ask
/// with a password is not safe: those 38 bits are a write for a chip that has none.
pub fn ask() -> impl Iterator<Item = Pulse> + Clone {
    question(Page::First, 0)
}

/// The same for any block, which [`TBlocks`](crate::TBlocks) hears. None when the page does not have it.
pub fn ask_for(page: Page, at: u8) -> Option<impl Iterator<Item = Pulse> + Clone> {
    (at < page.blocks()).then(|| question(page, at))
}

fn question(page: Page, at: u8) -> impl Iterator<Item = Pulse> + Clone {
    // To read, which page, a zero, and which block.
    let command = 0b10_0000 | u8::from(page == Page::Second) << 4 | at;
    let bits = (0..6).rev().map(move |bit| (if command >> bit & 1 == 1 { ONE } else { ZERO }, GAP));
    [(SETTLE, START)].into_iter().chain(bits).flat_map(|(on, off)| [Pulse::high(on * CYCLE), Pulse::low(off * CYCLE)])
}

/// Hears whether a T5577 answers [`ask`], which only one without a password does.
///
/// What counts is what the block says: that there is no password, and that the chip sends in the way in which it was heard.
/// So no card is taken for it that only sends the same bits again and again.
#[derive(Clone, Debug)]
pub struct Open {
    bits: Bits,
    config: u32,
}

impl Open {
    /// What an open chip with this card would answer. None for a card that no reader hears.
    ///
    /// A chip that marks where its code starts does so before each time that it says the block too (4.7).
    pub fn new(card: &Card) -> Option<Self> {
        let config = card.t5577()?.blocks()[0];
        let has_mark = config & HAS_TERMINATOR != 0;
        let bits = if has_mark { Bits::marked() } else { Bits::new(card.protocol().shape().line) };
        Some(Self { bits, config })
    }

    /// What a chip answers that was just [unlocked](unlock) or [opened](open).
    pub const fn unlocked() -> Self {
        Self { bits: Bits::new(Line::Manchester { half: 32 }), config: EM4100 }
    }

    /// Whether it answered.
    pub fn feed(&mut self, pulse: Pulse) -> bool {
        let config = self.config;
        // Nothing marks where the block starts, and where the phase tells the bits nobody knows which one is a one.
        let is_it = |bits: u32| (0..32).any(|turn| is_for_same(bits.rotate_left(turn), config));
        let find = |register: &Register<[u32]>| register.again().filter(|bits| is_it(*bits) || is_it(!bits));
        self.bits.feed(pulse, find).is_some()
    }
}

/// Whether two chips with these first blocks have the same card.
pub(crate) const fn is_for_same(one: u32, other: u32) -> bool {
    /// What they may have otherwise: the key that keeps some of it from changing, how they say the rate, the wave for the
    /// phase, and whether they start late.
    const ITS_OWN: u32 = 0xF0FE_0C01;

    (one ^ other) & !ITS_OWN == 0
}

/// The chip has two pages. The first one has what it sends, and the second one who made it and how strong it sends.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Page {
    First,
    Second,
}

impl Page {
    pub const fn blocks(self) -> u8 {
        match self {
            Self::First => BLOCKS as u8,
            Self::Second => 4,
        }
    }
}

/// Writes one block. None when the page does not have it.
///
/// One that is locked can never be written again, by anybody. Upstream can not lock, and says so with a zero where the
/// lock goes.
pub fn write_block(page: Page, at: u8, data: u32, is_locked: bool, password: Password) -> Option<Write> {
    let mut write = Write::EMPTY;
    write.steps[0] = Step { page, at, data, is_locked, password };
    write.count = 1;
    (at < page.blocks()).then_some(write)
}

/// What goes into one place of a chip.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Block {
    pub page: Page,
    pub at: u8,
    pub data: u32,
}

/// Writes only these blocks, in this order, and leaves the others as they are. None of them is locked.
///
/// `password` is the one that the card has at the start, and it is sent with each of them. So a new block 7 or a new
/// password bit in block 0 comes last, because a card that has taken it wants the next one with the new password.
///
/// None for no blocks, for more than nine, and for one that the page does not have.
pub fn write_blocks(blocks: &[Block], password: Password) -> Option<Write> {
    let mut write = Write::EMPTY;
    for (step, block) in write.steps.get_mut(..blocks.len())?.iter_mut().zip(blocks) {
        let Block { page, at, data } = *block;
        *step = *write_block(page, at, data, false, password)?.steps.first()?;
    }
    write.count = blocks.len() as u8;
    (write.count > 0).then_some(write)
}

/// How long the field is off before the next password is tried, in milliseconds.
pub const BETWEEN: u32 = 8;

/// A write, as the times for which the field is on (high) and off (low). The field is on after it too.
#[derive(Clone, Debug)]
pub struct Write {
    steps: [Step; STEPS],
    count: u8,
    step: u8,
    /// Each is a time with the field on and the gap that ends it.
    pair: u8,
    is_gap: bool,
}

#[derive(Clone, Copy, Debug)]
struct Step {
    page: Page,
    at: u8,
    data: u32,
    is_locked: bool,
    password: Password,
}

// All in cycles.
const WAIT: u32 = 400;
/// Before a question, which goes out only once.
const SETTLE: u32 = 1000;
/// The chip needs 700 to keep a block.
const KEEP: u32 = 700 + WAIT;
const START: u32 = 30;
const GAP: u32 = 18;
const ZERO: u32 = 24;
const ONE: u32 = 56;

impl Write {
    const EMPTY: Self = Self {
        steps: [Step { page: Page::First, at: 0, data: 0, is_locked: false, password: None }; STEPS],
        count: 0,
        step: 0,
        pair: 0,
        is_gap: false,
    };

    fn push(&mut self, at: usize, data: u32, password: Password) {
        if let Some(step) = self.steps.get_mut(usize::from(self.count)) {
            *step = Step { page: Page::First, at: at as u8, data, is_locked: false, password };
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
        let page = match self.page {
            Page::First => 0b10,
            Page::Second => 0b11,
        };
        let tail = u128::from(self.is_locked) << 35 | u128::from(self.data) << 3 | u128::from(self.at);
        match self.password {
            None => (page << 36 | tail, 38),
            Some(password) => (page << 68 | u128::from(password) << 36 | tail, 70),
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

/// A line of a password list that is none of the three a line may be.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct BadLine;

/// Reads one line of the person's `/ext/lfrfid/passwords.txt`, which is tried after the [`PASSWORDS`] on a card whose
/// password nobody knows. Upstream keeps these only in its C source; here they are a file that a person or an agent can
/// add to.
///
/// A line is eight hex digits, with an optional `0x` and spaces between the bytes, such as `51243648`, `0x51243648` or
/// `51 24 36 48`. An empty line, or one that begins with `#`, is nothing. Anything else is a [`BadLine`], which the
/// caller counts and skips. The byte-order mark that some editors put at the start of a file is let through.
pub fn password_in(line: &str) -> Result<Option<u32>, BadLine> {
    let line = line.strip_prefix('\u{feff}').unwrap_or(line).trim();
    if line.is_empty() || line.starts_with('#') {
        return Ok(None);
    }
    let body = line.strip_prefix("0x").or_else(|| line.strip_prefix("0X")).unwrap_or(line);
    let mut value = 0u32;
    let mut digits = 0;
    for letter in body.chars().filter(|letter| *letter != ' ') {
        let digit = letter.to_digit(16).ok_or(BadLine)?;
        value = value.checked_shl(4).ok_or(BadLine)? | digit;
        digits += 1;
    }
    (digits == 8).then_some(value).map(Some).ok_or(BadLine)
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
