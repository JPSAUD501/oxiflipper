// SPDX-License-Identifier: GPL-3.0-only

//! The two chips that a 125 kHz blank has, as their data sheets describe them: the ATA5577C (DS70005357B) and the
//! EM4205/4305 (version 6.0). They follow the gaps in the field and nothing else, and are written from those pages and not
//! from the crate that writes to them, so that a mistake there is not repeated here.
//!
//! What is left out: of the T5577 the start marker of its extended mode, the late start, the one-time bit and the test
//! mode; of the EM4305 the pigeon mode, the late modulation and the command that disables it. Whether the field is strong
//! enough to keep a block is for a test to say.
//!
//! The T5577 and the EM4305 of the emulator do the same, for the firmware: `scripts/emulator/patches`.

use std::collections::VecDeque;

use oxiflipper_signal::{Carrier, Level, Pulse};

/// A wave of the field that is the clock of a chip, in microseconds.
const CYCLE: u32 = 8;
/// How long the field is on before a chip takes a command, in waves.
const AWAKE: u32 = 375;

/// What lies on the back of a pretend device.
#[derive(Clone, Debug)]
pub enum Chip {
    T5577(T5577),
    Em4305(Em4305),
}

impl From<T5577> for Chip {
    fn from(chip: T5577) -> Self {
        Self::T5577(chip)
    }
}

impl From<Em4305> for Chip {
    fn from(chip: Em4305) -> Self {
        Self::Em4305(chip)
    }
}

impl Chip {
    /// The field came on.
    pub(crate) fn wake(&mut self) {
        match self {
            Self::T5577(chip) => chip.reset(),
            Self::Em4305(chip) => (chip.is_known, chip.reply) = (false, None),
        }
    }

    /// Follows a field with these gaps, which came on for it. It is off after the last one, or `stays` on.
    pub(crate) fn follow(&mut self, gaps: &[Pulse], stays: bool) {
        // The time with the field on before each gap, and the gap.
        let mut pairs = Vec::new();
        let mut on = 0;
        for pulse in gaps {
            match pulse.level() {
                Level::High => on += pulse.length() / CYCLE,
                Level::Low => pairs.push((std::mem::take(&mut on), pulse.length() / CYCLE)),
            }
        }
        match self {
            Self::T5577(chip) => chip.follow(&pairs, on, stays),
            Self::Em4305(chip) => chip.follow(&pairs, on),
        }
    }

    /// What it does to the field from now on.
    pub(crate) fn sends(&self) -> Sends {
        match self {
            Self::T5577(chip) => chip.sends(),
            Self::Em4305(chip) => chip.sends(),
        }
    }
}

/// What a T5577 sends until it is told something else.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Mode {
    /// Its card, or the two blocks of the second page that say who made it.
    Regular(usize),
    /// One block of a page.
    Block(usize, usize),
    /// It waits for its password.
    Silent,
}

/// An ATA5577C.
#[derive(Clone, Debug)]
pub struct T5577 {
    pages: [[u32; 8]; 2],
    locked: [[bool; 8]; 2],
    lost: u32,
    mode: Mode,
}

impl T5577 {
    const PASSWORD: u32 = 1 << 4;
    const ANSWERS_ON_REQUEST: u32 = 1 << 9;
    const TERMINATOR: u32 = 1 << 3;

    /// One with these eight blocks. The first one says how it sends, and the last one is the password when that says so.
    pub fn new(blocks: [u32; 8]) -> Self {
        let made_by = [0, 0xE015_0A48, 0x1234_5678, 0, 0, 0, 0, 0];
        let mut chip = Self { pages: [blocks, made_by], locked: [[false; 8]; 2], lost: 0, mode: Mode::Silent };
        chip.reset();
        chip
    }

    /// One from the factory: Manchester at 32 waves for a bit, two blocks, and nothing in them.
    pub fn blank() -> Self {
        Self::new([0x0008_8040, 0, 0, 0, 0, 0, 0, 0])
    }

    /// The same, but with a password that gates writing, so a reader still hears the card but a write needs the password.
    pub fn with_password(mut self, password: u32) -> Self {
        self.pages[0][0] |= Self::PASSWORD;
        self.pages[0][7] = password;
        self.reset();
        self
    }

    /// The blocks of the first page.
    pub fn blocks(&self) -> [u32; 8] {
        self.pages[0]
    }

    /// The block never changes again.
    pub fn lock(&mut self, block: usize) {
        self.locked[0][block] = true;
    }

    /// The next writes are lost, as when the card is too far away. The chip goes on as if it had heard nothing.
    pub fn lose(&mut self, writes: u32) {
        self.lost = writes;
    }

    fn reset(&mut self) {
        let waits = Self::PASSWORD | Self::ANSWERS_ON_REQUEST;
        self.mode = if self.pages[0][0] & waits == waits { Mode::Silent } else { Mode::Regular(0) };
    }

    fn follow(&mut self, pairs: &[(u32, u32)], last: u32, stays: bool) {
        let mut command: Option<Vec<bool>> = None;
        for (on, gap) in pairs {
            // More than this without a gap is the end of a command.
            if *on > 64
                && let Some(bits) = command.take()
            {
                self.obey(&bits, *on);
            }
            match &mut command {
                None if (8..=50).contains(gap) && *on >= AWAKE => command = Some(Vec::new()),
                None => {}
                Some(bits) => match on {
                    16..=32 => bits.push(false),
                    48..=64 => bits.push(true),
                    _ => {
                        command = None;
                        self.go_on(0);
                    }
                },
            }
        }
        if let Some(bits) = command {
            self.obey(&bits, if stays { u32::MAX } else { last });
        }
    }

    /// Back to the card, from a chip that has not been silent.
    fn go_on(&mut self, page: usize) {
        if self.mode != Mode::Silent {
            self.mode = Mode::Regular(page);
        }
    }

    /// Table 5-1. `on` is for how long the field is on after the command, in waves.
    fn obey(&mut self, bits: &[bool], on: u32) {
        let number = |bits: &[bool]| bits.iter().fold(0u32, |number, bit| number << 1 | u32::from(*bit));
        let [is_command, page, rest @ ..] = bits else { return };
        let page = usize::from(*page);
        if !is_command {
            return if rest.is_empty() && page == 0 { self.reset() } else { self.go_on(0) };
        }
        let has_password = self.pages[0][0] & Self::PASSWORD != 0;
        let (password, rest) = if has_password && rest.len() >= 32 { rest.split_at(32) } else { (&[][..], rest) };
        let is_open = !has_password || !password.is_empty() && number(password) == self.pages[0][7];
        match rest {
            // Only the password: the chip that waited for it begins.
            [] if has_password && is_open => self.mode = Mode::Regular(0),
            [false, at @ ..] if is_open && at.len() == 3 => self.mode = Mode::Block(page, number(at) as usize),
            [lock, rest @ ..] if is_open && rest.len() == 35 => {
                let (data, at) = rest.split_at(32);
                self.write(page, number(at) as usize, number(data), *lock, on);
            }
            _ => self.go_on(page),
        }
    }

    fn write(&mut self, page: usize, at: usize, data: u32, lock: bool, on: u32) {
        /// 5.6 ms.
        const PROGRAMS: u32 = 700;

        if self.lost > 0 {
            self.lost -= 1;
            return self.go_on(page);
        }
        if !self.locked[page][at] {
            // Without the field in the middle of it, nobody knows what the block has.
            if on < PROGRAMS {
                return self.go_on(page);
            }
            (self.pages[page][at], self.locked[page][at]) = (data, lock);
        }
        self.mode = Mode::Block(page, at);
    }

    fn sends(&self) -> Sends {
        let config = self.pages[0][0];
        let is_extended = config >> 28 == 6 && config >> 17 & 1 == 1;
        let cycles = match config >> 18 & 7 {
            _ if is_extended => 2 * ((config >> 18 & 0x3F) + 1),
            rate => [8, 16, 32, 40, 50, 64, 100, 128][rate as usize],
        };
        let code = match config >> 12 & 0x1F {
            0 => Coding::Direct,
            1 => Coding::Psk1,
            7 => Coding::Fsk2a,
            8 => Coding::Manchester,
            0x10 => Coding::Biphase { splits: true },
            0x18 => Coding::Biphase { splits: false },
            other => panic!("nothing here is sent in the way {other:#x}"),
        };
        let words = match self.mode {
            Mode::Silent => return Sends::NOTHING,
            Mode::Block(page, at) => vec![self.pages[page][at]],
            Mode::Regular(1) => self.pages[1][1..=2].to_vec(),
            Mode::Regular(_) => match (config >> 5 & 7) as usize {
                0 => vec![config],
                last => self.pages[0][1..=last].to_vec(),
            },
        };
        let bits = words.iter().flat_map(|word| (0..32).rev().map(move |at| word >> at & 1 == 1)).collect();
        // Whenever it begins, the first bit is a zero.
        let has_mark = !is_extended && config & Self::TERMINATOR != 0;
        Sends { has_mark, ..Sends::new(code, cycles, vec![false], bits) }
    }
}

/// An EM4205 or an EM4305.
#[derive(Clone, Debug)]
pub struct Em4305 {
    words: [u32; 16],
    /// It was given its password since the field came on.
    is_known: bool,
    /// What it says before it goes on, and how long ago it began to, in waves.
    reply: Option<(Vec<bool>, u32)>,
}

impl Em4305 {
    const PASSWORD: usize = 2;
    const CONFIG: usize = 4;
    const LOCKS_READING: u32 = 1 << 18;
    const LOCKS_WRITING: u32 = 1 << 20;

    pub fn new(words: [u32; 16]) -> Self {
        Self { words, is_known: false, reply: None }
    }

    /// One from the factory: biphase at 32 waves for a bit, up to word 8, and nothing in them.
    pub fn blank() -> Self {
        let mut words = [0; 16];
        words[Self::CONFIG] = 8 << 14 | 2 << 6 | 15;
        Self::new(words)
    }

    pub fn words(&self) -> [u32; 16] {
        self.words
    }

    /// From now on it takes a word only after this password.
    pub fn lock(&mut self, password: u32) {
        self.words[Self::PASSWORD] = password;
        self.words[Self::CONFIG] |= Self::LOCKS_WRITING;
    }

    /// The same, as a builder.
    pub fn lock_with(mut self, password: u32) -> Self {
        self.lock(password);
        self
    }

    fn follow(&mut self, pairs: &[(u32, u32)], last: u32) {
        /// Longer than a zero.
        const STOP: u32 = 40;

        let mut command: Option<Vec<bool>> = None;
        let ends = [(last, 0)];
        for (on, gap) in pairs.iter().chain(&ends) {
            if let Some(bits) = &mut command {
                // A bit is 32 waves, and the gap of a zero comes in the second half of its own.
                let ones = on.saturating_sub(if *gap > 0 { 16 } else { 0 }) / 32;
                for passed in 1..=ones {
                    bits.push(true);
                    if let Some(is_command) = Self::is_whole(bits) {
                        self.obey(is_command.then_some(&bits[..]), on - 32 * passed);
                        command = None;
                        break;
                    }
                }
            }
            if let Some(bits) = &mut command
                && (1..STOP).contains(gap)
            {
                bits.push(false);
                if let Some(is_command) = Self::is_whole(bits) {
                    self.obey(is_command.then_some(&bits[..]), 0);
                    command = None;
                }
            } else if *gap >= STOP {
                command = Some(Vec::new());
            }
        }
    }

    /// Whether the bits are a command, or can be none. None while more have to come.
    fn is_whole(bits: &[bool]) -> Option<bool> {
        let length = match bits {
            [true, ..] => return Some(false),
            [_, a, b, c, parity, ..] if a ^ b ^ c != *parity => return Some(false),
            [_, false, false, true, ..] => 50,
            [_, false, true, false, ..] => 57,
            [_, true, false, false, ..] => 12,
            [_, _, _, _, ..] => return Some(false),
            _ => return None,
        };
        (bits.len() == length).then_some(true)
    }

    /// `ago` is for how long the field is on after the command, in waves.
    fn obey(&mut self, command: Option<&[bool]>, ago: u32) {
        let Some(bits) = command else { return self.reply = None };
        let has_login = |lock: u32| self.is_known || self.words[Self::CONFIG] & lock == 0;
        let answer = match &bits[1..4] {
            [false, false, true] => {
                self.is_known = Self::data(&bits[5..]) == Some(self.words[Self::PASSWORD]);
                self.is_known.then(Vec::new)
            }
            [false, true, false] => {
                let (at, data) = (Self::place(&bits[5..12]), Self::data(&bits[12..]));
                let may = has_login(Self::LOCKS_WRITING);
                at.zip(data).filter(|(at, _)| may && *at != 1 && *at < 14 && !self.is_protected(*at)).map(
                    |(at, data)| {
                        self.words[at] = data;
                        Vec::new()
                    },
                )
            }
            _ => {
                let may = has_login(Self::LOCKS_READING);
                let at = Self::place(&bits[5..12]);
                at.filter(|at| *at != Self::PASSWORD && (*at < 2 || may)).map(|at| Self::rows(self.words[at]))
            }
        };
        let mut reply = vec![false, false, false, false, answer.is_some(), false, answer.is_some(), answer.is_none()];
        reply.extend(answer.unwrap_or_default());
        self.reply = Some((reply, ago));
    }

    fn is_protected(&self, at: usize) -> bool {
        (self.words[14] | self.words[15]) >> at & 1 == 1
    }

    fn is_even(bits: &[bool]) -> bool {
        bits.iter().filter(|bit| **bit).count() % 2 == 0
    }

    fn place(bits: &[bool]) -> Option<usize> {
        Self::is_even(bits).then(|| bits[..4].iter().rev().fold(0, |at, bit| at << 1 | usize::from(*bit)))
    }

    /// Table 12: four bytes with a parity each, and then the parities of the columns and a zero.
    fn data(bits: &[bool]) -> Option<u32> {
        let rows: Vec<&[bool]> = bits.chunks(9).collect();
        let are_columns = (0..8).all(|at| Self::is_even(&rows.iter().map(|row| row[at]).collect::<Vec<_>>()));
        let is_right = rows[..4].iter().all(|row| Self::is_even(row)) && are_columns && !rows[4][8];
        let bytes = rows[..4].iter().flat_map(|row| &row[..8]);
        is_right.then(|| bytes.rev().fold(0, |word, bit| word << 1 | u32::from(*bit)))
    }

    fn rows(word: u32) -> Vec<bool> {
        let bits: Vec<bool> = (0..32).map(|at| word >> at & 1 == 1).collect();
        let mut all = Vec::new();
        for row in bits.chunks(8) {
            all.extend(row);
            all.push(!Self::is_even(row));
        }
        all.extend((0..8).map(|at| bits[at] ^ bits[at + 8] ^ bits[at + 16] ^ bits[at + 24]));
        all.push(false);
        all
    }

    fn sends(&self) -> Sends {
        let config = self.words[Self::CONFIG];
        let code = match config >> 6 & 0xF {
            1 => Coding::Manchester,
            2 => Coding::Biphase { splits: false },
            other => panic!("the chip does not send in the way {other}"),
        };
        let last = (config >> 14 & 0xF) as usize;
        let bits = self.words[5..=last].iter().flat_map(|word| (0..32).map(move |at| word >> at & 1 == 1)).collect();
        let (first, ago) = self.reply.clone().unwrap_or_default();
        let mut sends = Sends::new(code, 2 * ((config & 0x3F) + 1), first, bits);
        sends.skip(ago);
        sends
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Coding {
    /// The level of the bit.
    Direct,
    /// Each half of a bit has another level, and the first one is the level of the bit.
    Manchester,
    /// The level changes with every bit, and once more inside of a one when it `splits` those, or else of a zero.
    Biphase { splits: bool },
    /// Waves of 8 for a zero and of 10 for a one.
    Fsk2a,
    /// Waves of 2, whose phase turns where a bit is not like the one before it.
    Psk1,
}

/// What a chip does to the field: whether it loads it, and for how many waves of it.
#[derive(Clone, Debug)]
pub(crate) struct Sends {
    code: Coding,
    cycles: u32,
    /// What comes once, before the rest again and again.
    first: VecDeque<bool>,
    bits: Vec<bool>,
    /// There is a mark before each round of them.
    has_mark: bool,
    at: usize,
    /// The last level, the last bit, and how far a wave reached into the bit that is next.
    level: bool,
    before: bool,
    over: u32,
    steps: VecDeque<(bool, u32)>,
}

impl Sends {
    const NOTHING: Self = Self {
        code: Coding::Direct,
        cycles: 0,
        first: VecDeque::new(),
        bits: Vec::new(),
        has_mark: false,
        at: 0,
        level: false,
        before: false,
        over: 0,
        steps: VecDeque::new(),
    };

    fn new(code: Coding, cycles: u32, first: Vec<bool>, bits: Vec<bool>) -> Self {
        Self { code, cycles, first: first.into(), bits, ..Self::NOTHING }
    }

    fn step(&mut self) -> Option<(bool, u32)> {
        while self.steps.is_empty() {
            let bit = match self.first.pop_front() {
                Some(bit) => bit,
                None => {
                    let bit = *self.bits.get(self.at)?;
                    if self.at == 0 && self.has_mark {
                        self.mark();
                    }
                    self.at = (self.at + 1) % self.bits.len();
                    bit
                }
            };
            self.send(bit);
        }
        self.steps.pop_front()
    }

    /// The sequence terminator (4.7, and figures 4-10 and 4-11): twice a one and then as long without modulation, which for
    /// Manchester is a field that is loaded all the time.
    fn mark(&mut self) {
        let rests = match self.code {
            Coding::Manchester => true,
            Coding::Fsk2a => false,
            _ => return,
        };
        for _ in 0..2 {
            self.over = 0;
            self.send(true);
            self.steps.push_back((rests, self.cycles));
        }
        self.over = 0;
    }

    fn send(&mut self, bit: bool) {
        let (cycles, half) = (self.cycles, self.cycles / 2);
        match self.code {
            Coding::Direct => self.steps.push_back((bit, cycles)),
            Coding::Manchester => self.steps.extend([(bit, half), (!bit, half)]),
            Coding::Biphase { splits } => {
                self.level = !self.level;
                self.steps.push_back((self.level, half));
                if bit == splits {
                    self.level = !self.level;
                }
                self.steps.push_back((self.level, half));
            }
            Coding::Fsk2a => {
                let half = if bit { 5 } else { 4 };
                while self.over < cycles {
                    self.steps.extend([(true, half), (false, half)]);
                    self.over += 2 * half;
                }
                self.over -= cycles;
            }
            Coding::Psk1 => {
                self.level ^= bit != self.before;
                self.before = bit;
                self.steps.extend((0..half).flat_map(|_| [(self.level, 1), (!self.level, 1)]));
            }
        }
    }

    fn skip(&mut self, mut waves: u32) {
        while waves > 0
            && let Some((level, length)) = self.step()
        {
            if length > waves {
                self.steps.push_front((level, length - waves));
            }
            waves = waves.saturating_sub(length);
        }
    }

    /// As a reader has it that makes this field. One of half the frequency is in step with a wave of two, so that it sees
    /// its phase and not the wave.
    pub fn heard_in(mut self, field: Carrier) -> impl Iterator<Item = Pulse> {
        let is_phase = field.frequency < 100_000 && self.code == Coding::Psk1;
        let mut next = move || {
            let step = self.step()?;
            Some(if is_phase { (step.0, 1 + self.step().map_or(0, |step| step.1)) } else { step })
        };
        let mut waiting = next();
        std::iter::from_fn(move || {
            /// A second. A chip may stay at one level for ever.
            const LONGEST: u32 = 125_000;

            let (level, mut length) = waiting.take()?;
            loop {
                waiting = next();
                match waiting {
                    Some((other, more)) if other == level && length < LONGEST => length += more,
                    _ => break,
                }
            }
            Some(Pulse::new(if level { Level::High } else { Level::Low }, length * CYCLE))
        })
    }
}
