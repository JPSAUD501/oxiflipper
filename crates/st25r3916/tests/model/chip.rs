// SPDX-License-Identifier: GPL-3.0-only

//! The registers of the chip, its FIFO, its interrupts and the part of it that is a card, from the data sheet, DS12484
//! revision 8. It stops the test when it is told something that the data sheet forbids.

use std::collections::VecDeque;

use oxiflipper_nfc::{Checksum, Technology};

pub const FIFO: usize = 512;
/// What it asks for more at, and what it wants to be read at.
const FIFO_LOW: usize = 200;
const FIFO_HIGH: usize = 300;

pub const OSCILLATOR: u32 = 1 << 7;
const WATER_LEVEL: u32 = 1 << 6;
pub const RECEIVING: u32 = 1 << 5;
pub const RECEIVED: u32 = 1 << 4;
pub const SENT: u32 = 1 << 3;
pub const COLLISION: u32 = 1 << 2;
pub const DONE: u32 = 1 << 15;
pub const NO_RESPONSE: u32 = 1 << 14;
pub const FIELD_ON: u32 = 1 << 12;
pub const FIELD_OFF: u32 = 1 << 11;
pub const PARITY: u32 = 1 << 22;
pub const FRAMING: u32 = 1 << 20;
const CHOSEN_F: u32 = 1 << 27;
const CHOSEN_ASLEEP: u32 = 1 << 25;
const CHOSEN: u32 = 1 << 24;

pub const OPERATION: usize = 0x02;
const MODE: usize = 0x03;
const TYPE_A: usize = 0x05;
const PASSIVE_TARGET: usize = 0x08;
const AUXILIARY: usize = 0x0A;
const MASK_TIMER: usize = 0x0F;
pub const MASKS: usize = 0x16;
const COLLISION_PLACE: usize = 0x20;

/// The registers that do not start as zeros.
const DEFAULTS: [(usize, u8); 14] = [
    (0x03, 0x08),
    (0x0C, 0x2C),
    (0x0D, 0xD8),
    (0x0F, 0x08),
    (0x15, 0x80),
    (0x28, 0x70),
    (0x29, 0x70),
    (0x2A, 0x33),
    (0x2B, 0x33),
    (0x3F, 0x2A),
    (0x4C, 0x93),
    (0x55, 0x33),
    (0x68, 0x10),
    (0x69, 0x7C),
];

/// All that the chip was told until it had to say something, or to wait for a reader as a card.
#[derive(Clone, Debug)]
pub struct Said {
    pub command: u8,
    pub registers: [u8; 128],
    pub memory: [u8; 48],
    pub fifo: Vec<u8>,
    pub bits: usize,
}

/// What the chip wants from the rest of the world.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Act {
    StartCrystal,
    Measure,
    Send,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum State {
    Idle,
    /// It was woken, and is asked for this level of its number.
    Ready(usize),
    Active,
}

pub struct Chip {
    pub registers: [u8; 128],
    pub memory: [u8; 48],
    /// The register that keeps the chip from turning itself off too early.
    pub allows_heat: bool,
    pub supply: u8,
    /// It never says that a frame is over: one that it hears, or one that it sends as a card.
    pub never_ends: bool,
    /// Nobody answers on the bus, whose line is high then, or pulls the line of the interrupt.
    pub is_gone: bool,
    pub is_running: bool,
    pub is_transparent: bool,
    /// As a card, it hears what comes next.
    pub is_listening: bool,
    pub is_sending: bool,
    /// A field that is not its own.
    pub sees_field: bool,
    pub said: Vec<Said>,
    /// Goes up when whatever goes on is stopped.
    pub run: u32,
    /// The end of the last question.
    pub asked: Option<u64>,
    fifo: VecDeque<u8>,
    fifo_bits: u8,
    is_broken: bool,
    happened: u32,
    high_since: Option<u64>,
    state: State,
    was_asleep: bool,
}

impl Chip {
    pub fn new() -> Self {
        let mut chip = Self {
            registers: [0; 128],
            memory: [0; 48],
            allows_heat: false,
            supply: 200,
            never_ends: false,
            is_gone: false,
            is_running: false,
            is_transparent: false,
            is_listening: false,
            is_sending: false,
            sees_field: false,
            said: Vec::new(),
            run: 0,
            asked: None,
            fifo: VecDeque::new(),
            fifo_bits: 0,
            is_broken: false,
            happened: 0,
            high_since: None,
            state: State::Idle,
            was_asleep: false,
        };
        chip.set_default();
        chip
    }

    fn set_default(&mut self) {
        let operation = self.registers[OPERATION];
        self.registers = [0; 128];
        DEFAULTS.iter().for_each(|(address, value)| self.registers[*address] = *value);
        self.registers[OPERATION] = operation;
        self.allows_heat = false;
    }

    /// One transfer of the SPI.
    pub fn transfer(&mut self, now: u64, sent: &[u8], got: &mut [u8]) -> Option<Act> {
        if self.is_gone {
            got.fill(0xFF);
            return None;
        }
        self.is_transparent = false;
        let act = match *sent {
            [0xFC, 0x04, value] => {
                self.allows_heat = value == 0x10;
                None
            }
            [0xFB, address, ref values @ ..] if address < 0x40 => self.write(usize::from(address) + 0x40, values),
            [0xFB, address] => {
                self.read(usize::from(address & 0x3F) + 0x40, got);
                None
            }
            [first, ref values @ ..] if first < 0x40 => self.write(usize::from(first), values),
            [first] if first < 0x80 => {
                self.read(usize::from(first & 0x3F), got);
                None
            }
            [0x80, ref bytes @ ..] => {
                assert!(self.is_running, "the FIFO needs the crystal");
                self.fifo.extend(bytes);
                self.is_broken |= self.fifo.len() > FIFO;
                None
            }
            [first @ (0xA0 | 0xA8), ref bytes @ ..] => {
                assert!(self.is_running, "the memory needs the crystal");
                let start = if first == 0xA0 { 0 } else { 15 };
                self.memory[start..start + bytes.len()].copy_from_slice(bytes);
                None
            }
            [0x9F] => {
                assert!(
                    got.len() <= self.fifo.len(),
                    "{} bytes are read, and {} are there",
                    got.len(),
                    self.fifo.len()
                );
                let bytes = self.fifo.drain(..got.len());
                got.iter_mut().zip(bytes).for_each(|(to, from)| *to = from);
                None
            }
            [command] => self.command(command),
            _ => panic!("there is no transfer {sent:02X?}"),
        };
        self.look(now);
        act
    }

    fn write(&mut self, first: usize, values: &[u8]) -> Option<Act> {
        let was_on = self.registers[OPERATION] & 0x80 != 0;
        for (address, value) in (first..).zip(values) {
            assert!(address != MODE || self.is_running, "the mode needs the crystal");
            self.registers[address] = *value;
        }
        let is_on = self.registers[OPERATION] & 0x80 != 0;
        self.is_running &= is_on;
        (is_on && !was_on).then_some(Act::StartCrystal)
    }

    fn read(&mut self, first: usize, got: &mut [u8]) {
        for (address, value) in (first..).zip(got) {
            *value = match address {
                0x1A..=0x1D => {
                    let shift = (address - 0x1A) * 8;
                    let value = (self.happened >> shift) as u8;
                    self.happened &= !(0xFF << shift);
                    value
                }
                0x1E => self.fifo.len() as u8,
                0x1F => {
                    let broken = u8::from(self.is_broken) << 4;
                    (self.fifo.len() >> 8 << 6) as u8 | broken | self.fifo_bits << 1
                }
                0x25 => self.supply,
                0x31 => u8::from(self.sees_field) << 6 | u8::from(self.is_running) << 4,
                _ => self.registers[address],
            };
        }
    }

    fn command(&mut self, command: u8) -> Option<Act> {
        match command {
            0xC1 => self.set_default(),
            0xC2 => {
                self.stop();
                self.happened = 0;
            }
            0xC5..=0xC7 => {
                assert!(self.is_running, "it cannot send without the crystal");
                let [high, low] = [self.registers[0x22], self.registers[0x23]];
                self.say(command, usize::from(u16::from_be_bytes([high, low])));
                self.is_sending = true;
                return Some(Act::Send);
            }
            0xCD | 0xCE => {
                self.say(command, 0);
                self.state = State::Idle;
                self.was_asleep = command == 0xCE;
                self.is_listening = true;
            }
            0xD1 => self.is_listening = true,
            0xD5 => {}
            0xD6 | 0xDF => {
                assert!(self.is_running, "it cannot measure without the crystal");
                return Some(Act::Measure);
            }
            0xDB => self.clear_fifo(),
            0xDC => {
                assert!(self.is_running, "it cannot hear without the crystal");
                self.say(command, 0);
                self.is_transparent = true;
            }
            _ => panic!("the driver has no use for {command:02X}"),
        }
        None
    }

    fn say(&mut self, command: u8, bits: usize) {
        let fifo = self.fifo.iter().copied().collect();
        self.said.push(Said { command, registers: self.registers, memory: self.memory, fifo, bits });
    }

    /// Whatever goes on is over, and what the chip kept in mind for it is gone.
    pub fn stop(&mut self) {
        self.run += 1;
        self.is_sending = false;
        self.is_listening = false;
        self.asked = None;
        self.clear_fifo();
    }

    pub fn clear_fifo(&mut self) {
        self.fifo.clear();
        self.fifo_bits = 0;
        self.is_broken = false;
    }

    pub fn happen(&mut self, now: u64, interrupts: u32) {
        self.happened |= interrupts;
        self.look(now);
    }

    /// Sees whether the line is high.
    fn look(&mut self, now: u64) {
        let masks = self.registers[MASKS..MASKS + 4].try_into().expect("four of them");
        let is_high = self.happened & !u32::from_le_bytes(masks) != 0 && !self.is_transparent && !self.is_gone;
        self.high_since = is_high.then(|| self.high_since.unwrap_or(now));
    }

    pub fn high_since(&self) -> Option<u64> {
        self.high_since
    }

    /// The next byte to send.
    pub fn take(&mut self, now: u64) -> Option<u8> {
        let byte = self.fifo.pop_front();
        if self.fifo.len() + 1 == FIFO_LOW {
            self.happen(now, WATER_LEVEL);
        }
        byte
    }

    pub fn left(&self) -> usize {
        self.fifo.len()
    }

    /// Bits that were heard, the first one lowest.
    pub fn put(&mut self, now: u64, bits: &[bool]) {
        for part in bits.chunks(8) {
            self.fifo.push_back(part.iter().rev().fold(0, |byte, bit| byte << 1 | u8::from(*bit)));
            self.fifo_bits = part.len() as u8 % 8;
            if self.fifo.len() == FIFO_HIGH + 1 {
                self.happen(now, WATER_LEVEL);
            }
        }
        self.is_broken |= self.fifo.len() > FIFO;
        self.fifo.truncate(FIFO);
    }

    /// Whether it has a field of its own.
    pub fn has_field(&self) -> bool {
        self.registers[OPERATION] & 0x88 == 0x88 && self.is_running
    }

    pub fn looks_for_field(&self) -> bool {
        self.registers[OPERATION] & 0x03 != 0
    }

    pub fn can_hear(&self) -> bool {
        self.is_running && self.registers[OPERATION] & 0x40 != 0
    }

    pub fn is_card(&self) -> bool {
        self.registers[MODE] & 0x80 != 0
    }

    pub fn technology(&self) -> Technology {
        match (self.registers[MODE], self.registers[MODE + 1]) {
            (0x08 | 0x88, 0) => Technology::A,
            (0x14, 0) => Technology::B,
            (0x1C | 0xA4, 0x11) => Technology::F,
            (0x70, 0) => Technology::V,
            other => panic!("there is no mode {other:02X?}"),
        }
    }

    pub fn sends_parity(&self) -> bool {
        self.registers[TYPE_A] & 0x80 != 0
    }

    pub fn keeps_parity(&self) -> bool {
        self.registers[TYPE_A] & 0x40 != 0
    }

    pub fn takes_split(&self) -> bool {
        self.registers[TYPE_A] & 0x01 != 0
    }

    /// How long nothing is heard after a frame of its own.
    pub fn mask_time(&self) -> u64 {
        let step = if self.registers[MASK_TIMER + 3] & 0x08 != 0 { 512 } else { 64 };
        u64::from(self.registers[MASK_TIMER].max(4)) * step
    }

    /// How long it waits for an answer, when it does.
    pub fn wait_time(&self) -> Option<u64> {
        let steps = u16::from_be_bytes([self.registers[MASK_TIMER + 1], self.registers[MASK_TIMER + 2]]);
        let step = if self.registers[MASK_TIMER + 3] & 0x01 != 0 { 4096 } else { 64 };
        (steps != 0).then(|| u64::from(steps) * step)
    }

    /// Counted from the start of the question, which the answer goes on.
    pub fn collide(&mut self, now: u64, at: usize, is_parity: bool) {
        self.registers[COLLISION_PLACE] = (at << 1) as u8 | u8::from(is_parity);
        self.happen(now, COLLISION);
    }

    /// The field that it was a card in is gone.
    pub fn lose_field(&mut self) {
        self.state = State::Idle;
        self.was_asleep = false;
        self.run += 1;
        self.is_sending = false;
        self.asked = None;
    }

    /// What the chip answers by itself, if this question is for it. The first bits of the answer can be missing, because
    /// the reader said them.
    pub fn answer(&mut self, now: u64, question: &[u8], bits: usize) -> Option<Vec<bool>> {
        let off = self.registers[PASSIVE_TARGET];
        match self.technology() {
            Technology::A if off & 0x01 == 0 && self.state != State::Active => Some(self.choose_a(now, question, bits)),
            Technology::F if off & 0x04 == 0 => self.choose_f(now, question),
            _ => None,
        }
    }

    /// The answer is empty when the question was for the chip and none is due.
    fn choose_a(&mut self, now: u64, question: &[u8], bits: usize) -> Vec<bool> {
        let State::Ready(level) = self.state else {
            let is_woken = bits == 7 && (question == [0x52] || question == [0x26] && !self.was_asleep);
            if is_woken {
                self.state = State::Ready(0);
            }
            return if is_woken { as_bits(&self.memory[10..12]) } else { Vec::new() };
        };
        let has_seven = self.registers[AUXILIARY] >> 4 & 3 == 1;
        let number = &self.memory[..10];
        let part = match (has_seven, level) {
            (false, _) => [number[0], number[1], number[2], number[3]],
            (true, 0) => [0x88, number[0], number[1], number[2]],
            (true, _) => [number[3], number[4], number[5], number[6]],
        };
        let part = [&part[..], &[part.iter().fold(0, |sum, byte| sum ^ byte)]].concat();
        self.state = State::Idle;
        let [choose, count, known @ ..] = question else { return Vec::new() };
        if *choose != 0x93 + 2 * level as u8 {
            return Vec::new();
        }
        if *count == 0x70 {
            if known.split_last_chunk() != Some((&part[..], &Checksum::A.of(&question[..7]))) {
                return Vec::new();
            }
            let has_more = has_seven && level == 0;
            self.state = if has_more { State::Ready(1) } else { State::Active };
            let sak = self.memory[12 + level] & !0x04 | u8::from(has_more) << 2;
            if !has_more {
                self.happen(now, if self.was_asleep { CHOSEN_ASLEEP } else { CHOSEN });
            }
            return as_bits(&[&[sak][..], &Checksum::A.of(&[sak])].concat());
        }
        let (known, part) = (as_bits(known), as_bits(&part));
        let known = &known[..bits - 16];
        if !part.starts_with(known) {
            return Vec::new();
        }
        self.state = State::Ready(level);
        part[known.len()..].to_vec()
    }

    fn choose_f(&mut self, now: u64, question: &[u8]) -> Option<Vec<bool>> {
        let &[6, 0, high, low, wants, _, ref end @ ..] = question else { return None };
        let memory = &self.memory[15..36];
        let is_meant = [high, low].iter().zip(&memory[..2]).all(|(asked, mine)| *asked == 0xFF || asked == mine);
        if !is_meant || end != Checksum::F.of(&question[..6]) {
            return None;
        }
        let more = match wants {
            1 => &memory[..2],
            2 => &memory[19..21],
            _ => &[],
        };
        let mut answer = [&memory[2..19], more].concat();
        answer.insert(0, answer.len() as u8 + 1);
        answer.extend(Checksum::F.of(&answer));
        self.happen(now, CHOSEN_F);
        Some(as_bits(&answer))
    }
}

pub fn as_bits(bytes: &[u8]) -> Vec<bool> {
    bytes.iter().flat_map(|byte| (0..8).map(move |bit| byte >> bit & 1 != 0)).collect()
}

pub fn as_bytes(bits: &[bool]) -> Vec<u8> {
    bits.chunks(8).map(|part| part.iter().rev().fold(0, |byte, bit| byte << 1 | u8::from(*bit))).collect()
}
