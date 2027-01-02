// SPDX-License-Identifier: GPL-3.0-only

//! The bits of a signal that no protocol knows. This follows Momentum's `bin_raw.c`, which is by Skorpionm.

use core::mem;

use oxiflipper_files::{Data, Fault, Line};
use oxiflipper_signal::{Encoder, Level, Pulse};
use oxiflipper_stays::Stays;

use crate::Strength;

/// A signal of which only the shortest pulse is known, so all that can be said is whether it was high or low in each of
/// those.
///
/// A signal that comes again and again is kept once. One that comes as a few codes in turn is kept as those.
#[derive(Clone, Debug, Stays)]
pub struct BinRaw {
    pub(crate) pulse: u32,
    blocks: [Block; Self::BLOCKS],
    count: usize,
    bytes: [u8; Self::BYTES],
}

/// It ends with the last bit of its last byte, so the first bits of its first byte may mean nothing.
#[derive(Clone, Copy, Default, Debug, Stays)]
struct Block {
    start: u16,
    bits: u16,
}

/// Sends the blocks, one after the other.
#[derive(Clone, Copy, Debug)]
pub struct BinRawSender<'a> {
    bin_raw: &'a BinRaw,
    block: usize,
    bit: usize,
}

/// A [`Pulse`] in three bytes, because whoever looks for bits has to hold hundreds of them. Nothing in a signal is as long
/// as eight seconds, and what is becomes that.
#[derive(Clone, Copy, Debug)]
pub struct ShortPulse([u8; 3]);

impl ShortPulse {
    pub const NONE: Self = Self([0; 3]);
    const HIGH: u32 = 1 << 23;
}

impl From<Pulse> for ShortPulse {
    fn from(pulse: Pulse) -> Self {
        let level = if pulse.level() == Level::High { Self::HIGH } else { 0 };
        let [low, middle, high, _] = (level | pulse.length().min(Self::HIGH - 1)).to_le_bytes();
        Self([low, middle, high])
    }
}

impl From<&ShortPulse> for Pulse {
    fn from(&ShortPulse([low, middle, high]): &ShortPulse) -> Self {
        let bits = u32::from_le_bytes([low, middle, high, 0]);
        Self::new((bits & ShortPulse::HIGH != 0).into(), bits & !ShortPulse::HIGH)
    }
}

/// Waits for a signal that is louder than the noise, and finds the bits in it when it is over.
///
/// The pulses are in the room of whoever listens, which is the same one until [`BinRawFinder::hear`] finds something or
/// [`BinRawFinder::reset`] forgets it. What is left between two signals is only how loud the noise is.
#[derive(Debug)]
pub struct BinRawFinder {
    count: usize,
    step: Step,
    /// How loud it is when nobody sends, in thousandths of a dBm.
    noise: i32,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Step {
    /// Until the end of a signal whose start nobody heard.
    Skipping,
    Waiting,
    Hearing,
}

impl Block {
    fn size(self) -> usize {
        usize::from(self.bits).div_ceil(8)
    }
}

impl BinRaw {
    const BLOCKS: usize = 20;
    const BYTES: usize = 512;
    const ROOM: usize = Self::BYTES * 8;
    pub const EMPTY: Self =
        Self { pulse: 0, blocks: [Block { start: 0, bits: 0 }; Self::BLOCKS], count: 0, bytes: [0; Self::BYTES] };

    /// The shortest pulse, in microseconds.
    pub const fn pulse(&self) -> u32 {
        self.pulse
    }

    /// Each block, with how many bits it has. They end where its last byte does.
    pub fn blocks(&self) -> impl Iterator<Item = (u16, &[u8])> {
        self.all().iter().map(|block| (block.bits, self.bytes_of(*block)))
    }

    /// In all blocks together.
    pub fn bits(&self) -> u32 {
        self.all().iter().map(|block| u32::from(block.bits)).sum()
    }

    /// Its lines in a file, from `Protocol` on.
    pub fn lines(&self) -> impl Iterator<Item = Line<'_>> {
        let first = [
            Line::Field("Protocol", Data::Text("BinRAW")),
            Line::Field("Bit", Data::Number(self.bits())),
            Line::Field("TE", Data::Number(self.pulse)),
        ];
        let blocks = self.blocks().flat_map(|(bits, bytes)| {
            [Line::Field("Bit_RAW", Data::Number(bits.into())), Line::Field("Data_RAW", Data::Bytes(bytes))]
        });
        first.into_iter().chain(blocks)
    }

    pub const fn play(&self) -> BinRawSender<'_> {
        BinRawSender { bin_raw: self, block: 0, bit: 0 }
    }

    /// The next block of a file. Its bytes come one by one.
    pub(crate) fn start_block(&mut self, bits: u16) -> Result<(), Fault> {
        let start = self.all().last().map_or(0, |last| usize::from(last.start) + last.size());
        let block = Block { start: start as u16, bits };
        if bits == 0 || start + block.size() > Self::BYTES {
            return Err(Fault::OutOfRange);
        }
        if self.push(block) { Ok(()) } else { Err(Fault::TooMany) }
    }

    /// The bytes of the block that was started last.
    pub(crate) fn last_block(&mut self) -> &mut [u8] {
        let block = self.all().last().copied().unwrap_or_default();
        &mut self.bytes[block.start.into()..][..block.size()]
    }

    fn all(&self) -> &[Block] {
        &self.blocks[..self.count]
    }

    fn push(&mut self, block: Block) -> bool {
        let Some(place) = self.blocks.get_mut(self.count) else { return false };
        *place = block;
        self.count += 1;
        true
    }

    fn bytes_of(&self, block: Block) -> &[u8] {
        &self.bytes[block.start.into()..][..block.size()]
    }

    fn set(&mut self, bit: usize) {
        self.bytes[bit / 8] |= 0x80 >> (bit % 8);
    }

    /// Finds the bits in a signal. False when it is only noise, or too irregular.
    fn find(&mut self, pulses: &[ShortPulse]) -> bool {
        /// How many pulses long the silence between two codes is at least.
        const LEAST_GAP: u32 = 10;

        let Some((shortest, part, gap)) = shortest(pulses) else { return false };
        *self = Self { pulse: shortest / part, ..Self::EMPTY };
        match gap.checked_div(self.pulse) {
            None => false,
            Some(0..LEAST_GAP) => self.join(pulses),
            Some(_) if self.cut(pulses, gap) && self.choose() => true,
            // In an irregular signal a part can fit by chance, and then no two codes are the same.
            Some(_) if part > 1 && gap / shortest >= LEAST_GAP => {
                *self = Self { pulse: shortest, ..Self::EMPTY };
                self.cut(pulses, gap) && self.choose()
            }
            Some(_) => false,
        }
    }

    fn pulses_in(&self, pulse: Pulse) -> usize {
        ((pulse.length() + self.pulse / 2) / self.pulse) as usize
    }

    /// All of the signal is one block, up to the first noise.
    fn join(&mut self, pulses: &[ShortPulse]) -> bool {
        let counts = pulses.iter().map(|pulse| self.pulses_in(pulse.into())).take_while(|count| *count > 0);
        let bits = counts.fold(0, |bits: usize, count| (bits + count).min(Self::ROOM));
        let block = Block { start: 0, bits: bits as u16 };
        let mut at = block.size() * 8 - bits;
        for pulse in pulses.iter().map(Pulse::from) {
            let end = (at + self.pulses_in(pulse)).min(block.size() * 8);
            if pulse.level() == Level::High {
                (at..end).for_each(|bit| self.set(bit));
            }
            at = end;
        }
        self.push(block) && self.bytes.iter().any(|byte| *byte != 0)
    }

    /// Each code is a block, with the silence before it. The last one is the first block, because the end of a signal is
    /// where its codes are whole.
    fn cut(&mut self, pulses: &[ShortPulse], gap: u32) -> bool {
        let is_gap = |pulse: Pulse| pulse.is_near(gap, gap / 5);
        let Some(last) = pulses.iter().map(Pulse::from).rposition(is_gap) else { return false };
        let mut at = Self::ROOM;
        let mut end = at;
        for pulse in pulses[..last].iter().rev().map(Pulse::from) {
            let Some(from) = at.checked_sub(self.pulses_in(pulse)) else { return self.count > 0 };
            if pulse.level() == Level::High {
                (from..at).for_each(|bit| self.set(bit));
            }
            at = from;
            if is_gap(pulse) {
                if !self.push(Block { start: (at / 8) as u16, bits: (end - at) as u16 }) {
                    return true;
                }
                at &= !7;
                end = at;
            }
        }
        if end > at {
            self.push(Block { start: (at / 8) as u16, bits: (end - at) as u16 });
        }
        true
    }

    /// Leaves out what says nothing new, and puts the rest in the order in which it came.
    fn choose(&mut self) -> bool {
        let (blocks, count) = (self.blocks, self.count);
        let blocks = &blocks[..count];
        let times = |one: &&Block| blocks.iter().filter(|block| block.bits == one.bits).count();
        // The last of those that are as frequent, so from the other end the first.
        let most = blocks.iter().rev().max_by_key(times);
        let common = most.filter(|most| times(most) > 1).map(|most| most.bits);

        let is_common = |block: &Block| Some(block.bits) == common;
        let again = blocks.windows(2).find(|two| two.iter().all(is_common) && self.is_same(two[0], two[1]));
        if let Some([block, _]) = again {
            self.keep(core::slice::from_ref(block));
            return true;
        }
        // The same two codes in a row, some codes later.
        for first in 0..count.saturating_sub(2) {
            for second in first + 1..count - 1 {
                if self.is_same(blocks[first], blocks[second]) && self.is_same(blocks[first + 1], blocks[second + 1]) {
                    self.keep(&blocks[first..second]);
                    return true;
                }
            }
        }
        let Some(common) = common else { return false };
        let size = usize::from(common).div_ceil(8);
        self.count = 0;
        blocks.iter().rev().filter(|block| block.size() == size).for_each(|block| _ = self.push(*block));
        true
    }

    fn keep(&mut self, blocks: &[Block]) {
        self.count = 0;
        blocks.iter().rev().for_each(|block| {
            self.push(*block);
        });
    }

    /// The last byte does not count, because the end of a code is often heard wrong.
    fn is_same(&self, one: Block, other: Block) -> bool {
        let checked = one.size().max(2) - 1;
        let bytes = |block| &self.bytes_of(block)[..checked.min(block.size())];
        one.size() == other.size() && bytes(one) == bytes(other)
    }
}

/// Pulses of about the same length.
#[derive(Clone, Copy, Default, Debug)]
struct Class {
    length: f32,
    count: u16,
}

/// Takes out the most frequent, which is the first of those that are as frequent.
fn most(classes: &mut [Class]) -> Class {
    classes.iter_mut().rev().max_by_key(|class| class.count).map(mem::take).unwrap_or_default()
}

/// The shorter of the two most frequent pulses, in how many parts it has to be cut so that both are made of them, and the
/// longest silence that comes again, or 0.
fn shortest(pulses: &[ShortPulse]) -> Option<(u32, u32, u32)> {
    // The end of a recording is often noise.
    const NOISE: usize = 100;
    const ENOUGH: u16 = 40;

    let mut classes = [Class::default(); 20];
    let checked = if pulses.len() < 512 { pulses.len().checked_sub(NOISE)? } else { 512 };
    for pulse in pulses[..checked].iter().map(Pulse::from) {
        let length = pulse.length() as f32;
        let place =
            classes.iter_mut().find(|class| class.count == 0 || (length - class.length).abs() < class.length / 4.0);
        match place {
            Some(class) if class.count == 0 => *class = Class { length, count: 1 },
            Some(class) => {
                class.length += (length - class.length) * 0.05;
                class.count += 1;
            }
            None => {}
        }
    }
    let [first, second] = [most(&mut classes), most(&mut classes)];
    if first.count > ENOUGH && second.count == 0 {
        return Some((first.length as u32, 1, 0));
    }
    if first.count < ENOUGH || second.count < ENOUGH / 2 {
        return None;
    }
    let (short, long) = (first.length.min(second.length), first.length.max(second.length));
    // Neither has to be the shortest pulse: 400 and 600 are two and three times one of 200.
    let part = (1..5_u16).find(|part| {
        let ratio = long / (short / f32::from(*part));
        let rest = ratio - ratio as u32 as f32;
        !(0.2..=0.8).contains(&rest)
    });
    let gap = classes.iter().filter(|class| class.count > 2).map(|class| class.length as u32).max();
    Some((short as u32, part.unwrap_or(1).into(), gap.unwrap_or(0)))
}

impl BinRawFinder {
    /// Fewer pulses are not worth a look.
    const LEAST: usize = 128;
    /// In thousandths of a dBm, and so is the next.
    const FIRST_NOISE: i32 = -85_000;
    /// How much louder than the noise a signal is.
    const LOUDER: i32 = 7_000;

    pub const NEW: Self = Self { count: 0, step: Step::Skipping, noise: Self::FIRST_NOISE };

    /// A signal can be as long as there is room for. Upstream has room for 2048 pulses.
    pub fn feed(&mut self, room: &mut [ShortPulse], pulse: Pulse) {
        if self.step == Step::Hearing
            && let Some(place) = room.get_mut(self.count)
        {
            *place = pulse.into();
            self.count += 1;
        }
    }

    /// Forgets the signal, and does not take the rest of it for one.
    pub fn reset(&mut self) {
        self.step = Step::Skipping;
    }

    /// How loud it is now, which has to be asked ten times each second. Whether a signal just ended, and its bits were
    /// found. Only then there is something else in `found`.
    pub fn hear(&mut self, room: &[ShortPulse], strength: Strength, found: &mut BinRaw) -> bool {
        let strength = i32::from(strength.0) * 100;
        let loud = self.noise + Self::LOUDER;
        match self.step {
            Step::Waiting if strength > loud => (self.step, self.count) = (Step::Hearing, 0),
            Step::Waiting => self.noise += (strength - self.noise) / 5,
            _ if strength >= loud => {}
            Step::Skipping => self.step = Step::Waiting,
            Step::Hearing => {
                self.step = Step::Waiting;
                let Some(pulses) = room.get(..self.count).filter(|pulses| pulses.len() >= Self::LEAST) else {
                    return false;
                };
                let mut new = BinRaw::EMPTY;
                let is_found = new.find(pulses);
                if is_found {
                    found.clone_from(&new);
                }
                return is_found;
            }
        }
        false
    }
}

impl Iterator for BinRawSender<'_> {
    type Item = Pulse;

    fn next(&mut self) -> Option<Pulse> {
        let level = self.level()?;
        let mut length = 0_u32;
        while self.level() == Some(level) {
            length = length.saturating_add(self.bin_raw.pulse);
            self.bit += 1;
        }
        Some(Pulse::new(level, length))
    }
}

impl BinRawSender<'_> {
    fn level(&mut self) -> Option<Level> {
        let mut block = *self.bin_raw.all().get(self.block)?;
        if self.bit == block.bits.into() {
            (self.block, self.bit) = (self.block + 1, 0);
            block = *self.bin_raw.all().get(self.block)?;
        }
        let bytes = self.bin_raw.bytes_of(block);
        let at = bytes.len() * 8 - usize::from(block.bits) + self.bit;
        Some(if bytes[at / 8] & 0x80 >> (at % 8) == 0 { Level::Low } else { Level::High })
    }
}

impl Encoder for BinRawSender<'_> {
    fn again(&mut self) {
        (self.block, self.bit) = (0, 0);
    }
}
