// SPDX-License-Identifier: GPL-3.0-only

//! A chip with ARM's debug port at the other end of SWD: the same as in `tools/codes/debug/chip.h`, which the C of the
//! other apps talked to when it was recorded.

use oxiflipper_swd::{Event, Job, Probe, Pulses, Trouble, Work};

pub const FLASH: u32 = 0x0800_0000;
pub const RAM: u32 = 0x2000_0000;
const FLAKY: u32 = 0x3000_0000;
const LIST: u32 = 0xE00F_F000;
const SIZE: u32 = 0x1000;
const POWER: u32 = 1 << 28 | 1 << 30;

/// Where a part is, what it says about who made it, and what kind it is.
const COMPONENTS: [(u32, [u8; 5], u8, u32); 7] = [
    (LIST, [0x13, 0x04, 0x0A, 0x00, 0x00], 0x10, 0),
    (0xE000_E000, [0x0C, 0xB0, 0x0B, 0x00, 0x04], 0xE0, 0),
    (0xE000_1000, [0x02, 0xB0, 0x3B, 0x00, 0x04], 0xE0, 0),
    (0xE000_2000, [0x03, 0xB0, 0x2B, 0x00, 0x04], 0xE0, 0),
    (0xE000_0000, [0x01, 0xB0, 0x3B, 0x00, 0x04], 0xE0, 0),
    (0xE004_0000, [0xA1, 0xB9, 0x0B, 0x00, 0x04], 0x90, 0),
    (0xE004_1000, [0x25, 0xB9, 0x0B, 0x00, 0x04], 0x90, 0x4770_4A13),
];
const ENTRIES: [u32; 7] = [0xFFF0_F003, 0xFFF0_2003, 0xFFF0_3003, 0xFFF0_1003, 0xFFF4_1003, 0xFFF4_2003, 0];

#[derive(Clone, Copy)]
enum Phase {
    Lost,
    Idle,
    Asked { count: u32, bits: u32 },
    Turn { answer: u32 },
    Ack { count: u32, answer: u32 },
    Read { count: u32 },
    TurnToWrite,
    Write { count: u32, word: u32 },
    ParityOf(u32),
}

pub struct Chip {
    /// How often it says that it is busy before each access of a port.
    pub busy: u32,
    pub is_missing: bool,
    /// What the chip does to the line. Nothing when it lets go of it.
    pub out: Option<bool>,
    ones: u32,
    /// The bits after a reset of the line, for the 16 that take it from JTAG to SWD.
    switch: Option<(u32, u32)>,
    is_swd: bool,
    is_fresh: bool,
    phase: Phase,
    request: u32,
    word: u32,

    control: u32,
    select: u32,
    posted: u32,
    has_error: bool,
    was_busy: u32,
    width: u32,
    address: u32,

    pub ram: Vec<u32>,
    flaky: u32,
    pub is_halted: bool,
    pub halting: u32,
    value: u32,
    pub coprocessors: u32,
    pub registers: Vec<u32>,
}

impl Chip {
    pub fn new() -> Self {
        Self {
            busy: 0,
            is_missing: false,
            out: None,
            ones: 0,
            switch: None,
            is_swd: false,
            is_fresh: false,
            phase: Phase::Lost,
            request: 0,
            word: 0,
            control: 0,
            select: 0,
            posted: 0,
            has_error: false,
            was_busy: 0,
            width: 0,
            address: 0,
            ram: vec![0; SIZE as usize / 4],
            flaky: 0,
            is_halted: false,
            halting: 0,
            value: 0,
            coprocessors: 0x00F0_0000,
            registers: (0..128).map(|place| 0x1000_0000 + place * 0x0101_0101).collect(),
        }
    }

    pub fn pulses(&mut self, pulses: Pulses) -> u64 {
        let mut heard = 0;
        match pulses {
            Pulses::Drive { bits, count } => (0..count).for_each(|place| self.edge(bits >> place & 1 == 1)),
            Pulses::Listen { count } => {
                for place in 0..count {
                    let level = self.out.unwrap_or(true);
                    heard |= u64::from(level) << place;
                    self.edge(level);
                }
            }
            Pulses::Shift { .. } => panic!("it is not on JTAG"),
        }
        heard
    }

    pub fn work(&mut self, probe: &mut Probe, job: Job) -> Result<u32, Trouble> {
        let mut work = Work::new(job);
        let mut heard = 0;
        loop {
            match work.next(probe, heard) {
                Event::Pulses(pulses) => heard = self.pulses(pulses),
                Event::Word(_) => heard = 0,
                Event::Done(result) => return result,
            }
        }
    }

    /// The clock rises, with this on the data line.
    pub fn edge(&mut self, level: bool) {
        if self.is_missing {
            self.out = None;
            return;
        }
        if level {
            self.ones += 1;
        } else if core::mem::take(&mut self.ones) >= 50 {
            self.phase = if self.is_swd { Phase::Idle } else { Phase::Lost };
            self.is_fresh = true;
            self.out = None;
            self.switch = Some((0, 0));
        }
        if let Some((count, bits)) = self.switch {
            let bits = bits | u32::from(level) << count;
            self.switch = (count < 15).then_some((count + 1, bits));
            if count == 15 && bits == 0xE79E {
                self.is_swd = true;
                self.phase = Phase::Lost;
            }
        }
        self.phase = self.step(level);
    }

    fn step(&mut self, level: bool) -> Phase {
        match self.phase {
            Phase::Lost => Phase::Lost,
            Phase::Idle if level => Phase::Asked { count: 1, bits: 1 },
            Phase::Idle => Phase::Idle,
            Phase::Asked { count, bits } => {
                let bits = bits | u32::from(level) << count;
                if count < 7 {
                    return Phase::Asked { count: count + 1, bits };
                }
                let request = bits >> 1 & 0xF;
                let is_right = bits >> 6 == 2 && request.count_ones() % 2 == bits >> 5 & 1;
                if !is_right || self.is_fresh && request != 2 {
                    return Phase::Lost;
                }
                self.is_fresh = false;
                self.request = request;
                Phase::Turn { answer: self.begin() }
            }
            Phase::Turn { answer } => {
                self.out = Some(answer & 1 == 1);
                Phase::Ack { count: 1, answer }
            }
            Phase::Ack { count, answer } if count < 3 => {
                self.out = Some(answer >> count & 1 == 1);
                Phase::Ack { count: count + 1, answer }
            }
            Phase::Ack { answer: 1, .. } if self.request & 2 != 0 => {
                self.out = Some(self.word & 1 == 1);
                Phase::Read { count: 1 }
            }
            Phase::Ack { answer, .. } => {
                self.out = None;
                if answer == 1 { Phase::TurnToWrite } else { Phase::ParityOf(0) }
            }
            Phase::Read { count } if count < 32 => {
                self.out = Some(self.word >> count & 1 == 1);
                Phase::Read { count: count + 1 }
            }
            Phase::Read { count: 32 } => {
                self.out = Some(self.word.count_ones() % 2 == 1);
                Phase::Read { count: 33 }
            }
            Phase::Read { .. } => {
                self.out = None;
                Phase::ParityOf(0)
            }
            Phase::TurnToWrite => Phase::Write { count: 0, word: 0 },
            Phase::Write { count, word } => {
                let word = word | u32::from(level) << count;
                if count < 31 { Phase::Write { count: count + 1, word } } else { Phase::ParityOf(word) }
            }
            // The last pulse of a word that was written, and the one in which the line comes back after any other.
            Phase::ParityOf(word) => {
                if self.request & 2 == 0 && !self.is_refused() {
                    if level == (word.count_ones() % 2 == 1) { self.write(word) } else { self.has_error = true }
                }
                Phase::Idle
            }
        }
    }

    /// Whether the last request got another answer than that all is well.
    fn is_refused(&self) -> bool {
        self.was_busy > 0 || self.has_error && self.request & 0xD != 0
    }

    fn begin(&mut self) -> u32 {
        let (is_port, is_read, register) = (self.request & 1 != 0, self.request & 2 != 0, self.request & 0xC);
        match (is_port, is_read, register) {
            (false, true, 0) => self.word = 0x2BA0_1477,
            (false, true, 4) => {
                self.word = match self.select & 0xF {
                    0 => self.control | (self.control & POWER) << 1 | u32::from(self.has_error) << 5,
                    1 => 0x40,
                    2 => 0x1041_3041,
                    3 | 4 => 1,
                    _ => 0,
                };
            }
            (false, false, 0) => {}
            _ if self.has_error => return 4,
            _ if is_port && self.was_busy < self.busy => {
                self.was_busy += 1;
                return 2;
            }
            (_, true, _) => {
                self.word = self.posted;
                if is_port {
                    self.posted = self.port(register, None).unwrap_or_else(|| {
                        self.has_error = true;
                        0
                    });
                }
            }
            (_, false, _) => {}
        }
        self.was_busy = 0;
        1
    }

    fn write(&mut self, word: u32) {
        match (self.request & 1 != 0, self.request & 0xC) {
            (true, register) => self.has_error = self.port(register, Some(word)).is_none(),
            (false, 0) if word & 0x1E != 0 => self.has_error = false,
            (false, 4) if self.select & 0xF == 0 => self.control = word & POWER,
            (false, 8) => self.select = word,
            (false, _) => {}
        }
    }

    /// Reads, or writes when there is a word. Nothing means that there is nothing.
    fn port(&mut self, register: u32, word: Option<u32>) -> Option<u32> {
        if self.control >> 28 & 1 == 0 {
            return None;
        }
        let port = self.select >> 24;
        let put = |place: &mut u32| {
            *place = word.unwrap_or(*place);
            Some(*place)
        };
        Some(match (port, self.select & 0xF0 | register) {
            (2.., _) => 0,
            (_, 0x00) => return put(&mut self.width),
            (_, 0x04) => return put(&mut self.address),
            (0, 0x0C) => {
                let answer = self.memory(self.address, word)?;
                if self.width >> 4 & 1 == 1 {
                    self.address = self.address & !0x3FF | self.address.wrapping_add(4) & 0x3FF;
                }
                answer
            }
            (_, 0x0C) => return None,
            (0, 0xF8) => LIST | 3,
            (_, 0xF8) => !0,
            (0, 0xFC) => 0x2477_0011,
            (_, 0xFC) => 0x4477_0001,
            _ => 0,
        })
    }

    fn memory(&mut self, address: u32, word: Option<u32>) -> Option<u32> {
        let is_in = |start: u32| address.wrapping_sub(start) < SIZE;
        if is_in(FLASH) && word.is_none() {
            return Some(address.wrapping_mul(0x9E37_79B1));
        }
        if is_in(RAM) {
            let place = &mut self.ram[(address - RAM) as usize / 4];
            *place = word.unwrap_or(*place);
            return Some(*place);
        }
        if is_in(FLAKY) {
            self.flaky = (self.flaky + 1) % 3;
            return (self.flaky == 0).then_some(0x1234_5678);
        }
        match (address, word) {
            (0xE000_ED00, _) => Some(0x410F_C241),
            (0xE000_ED88, _) => {
                self.coprocessors = word.unwrap_or(self.coprocessors);
                Some(self.coprocessors)
            }
            (0xE000_EDF0, None) => Some(1 << 16 | u32::from(self.is_halted) << 17 | self.halting),
            (0xE000_EDF0, Some(word)) => {
                if word >> 16 == 0xA05F {
                    self.halting = word & 0xF;
                    let is_step = self.is_halted && word & 5 == 5;
                    self.registers[15] += if is_step { 2 } else { 0 };
                    self.is_halted = word & 3 == 3 || is_step;
                }
                Some(0)
            }
            (0xE000_EDF4, Some(word)) if self.is_halted => {
                let place = &mut self.registers[word as usize & 0x7F];
                if word >> 16 & 1 == 1 {
                    *place = self.value
                } else {
                    self.value = *place
                }
                Some(0)
            }
            (0xE000_EDF4, _) => Some(0),
            (0xE000_EDF8, _) => {
                self.value = word.unwrap_or(self.value);
                Some(self.value)
            }
            (_, Some(_)) => None,
            (_, None) => {
                let (base, who, kind, architecture) = COMPONENTS.iter().find(|(base, ..)| *base == address & !0xFFF)?;
                let offset = address & 0xFFF;
                let entry = ENTRIES.get(offset as usize / 4).filter(|_| *base == LIST);
                Some(entry.copied().unwrap_or(match offset {
                    0xFE0..0xFF0 => who[(offset as usize - 0xFE0) / 4].into(),
                    0xFD0 => who[4].into(),
                    0xFBC => *architecture,
                    0xFF0 => 0x0D,
                    0xFF4 => u32::from(*kind),
                    0xFF8 => 0x05,
                    0xFFC => 0xB1,
                    _ => 0,
                }))
            }
        }
    }
}
