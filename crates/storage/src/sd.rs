// SPDX-License-Identifier: GPL-3.0-only

//! An SD card over SPI: how it starts, and how its blocks come and go.
//!
//! It asks the card to check what it receives, and checks what it gets, so a bad contact is a retry and not a file
//! with wrong bytes. This follows the "Physical Layer Simplified Specification" of the SD Association, chapter 7.

use core::{fmt, ops::Range};

use crate::blocks::{BLOCK, Block, Blocks, Fault};

/// Where the card is plugged in: the bus, which others can use too, and the power.
///
/// Its functions come back when what they wait for is there. Once one of them, or one of a [`Line`], gives
/// [`Fault::Stopped`], all that wait give it, until the call of the storage ends.
pub trait Slot {
    /// It is [`Blocks::IS_SHARED`].
    const IS_SHARED: bool = true;

    type Turn<'a>: Turn
    where
        Self: 'a;
    /// How much is kept of a failure for [`Slot::went_wrong`]: [`Detail`], or only [`What`] for a program that has no
    /// room to tell anyone.
    type Reason: Reason;

    /// It is [`Blocks::run`].
    fn run<T>(work: impl FnOnce() -> T) -> impl Future<Output = T> {
        async { work() }
    }

    /// Waits for the bus, and has it until the turn is dropped.
    fn turn(&mut self) -> Result<Self::Turn<'_>, Fault>;
    /// Gives at least 74 clocks at the slow pace, with the card not selected. A card needs them to wake up.
    fn wake(&mut self) -> Result<(), Fault>;
    /// Takes the power from the card for as long as it needs to forget everything, where the hardware can do that.
    fn power_cycle(&mut self) -> Result<(), Fault>;
    /// Waits, with the bus free for others. It is [`Fault::Gone`] when the slot can tell that no card is in it.
    fn wait(&mut self, micros: u32) -> Result<(), Fault>;
    /// Hears why a call failed, for a log. It is once for a call, and not again for the next ones that fail in the same
    /// way. A slot that is empty is no failure, and one that only keeps [`What`] never hears it.
    fn went_wrong(&mut self, cause: Cause);
}

/// The bus, while it is ours.
pub trait Turn {
    type Line<'a>: Line
    where
        Self: 'a;

    /// Selects the card, until the line is dropped. That can be in the middle of a transfer. The card only stops
    /// driving its data line eight clocks after it was let go, so whoever does that gives them before anyone else reads
    /// from the bus.
    fn select(&mut self, pace: Pace) -> Self::Line<'_>;
}

/// The bus, while the card is selected. A card has to stay selected from a command to the end of its data, or it may
/// forget what it was doing. The one time that it does not have to is while it is busy with what it got, and then both
/// the line and the turn are dropped, for others to use the bus.
pub trait Line {
    fn write(&mut self, bytes: &[u8]) -> Result<(), Fault>;
    /// Reads while it sends ones, which is what a card takes for silence.
    fn read(&mut self, into: &mut [u8]) -> Result<(), Fault>;
    /// As [`Slot::wait`], but nobody else can use the bus.
    fn wait(&mut self, micros: u32) -> Result<(), Fault>;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pace {
    /// 400 kHz at most, which is all that a card has to take before it started.
    Slow,
    /// 25 MHz at most, which every card can take once it started.
    Fast,
    /// 50 MHz at most. The card was asked for it, and said yes.
    High,
}

/// What a card says about itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Identity([u8; 16]);

impl Identity {
    /// A number that the SD Association gives to each maker.
    pub fn maker(&self) -> u8 {
        self.0[0]
    }

    /// Two letters for who sells it.
    pub fn brand(&self) -> [u8; 2] {
        [self.0[1], self.0[2]]
    }

    pub fn product(&self) -> [u8; 5] {
        core::array::from_fn(|n| self.0[3 + n])
    }

    /// The version of the product, as two digits: `(8, 0)` is 8.0.
    pub fn revision(&self) -> (u8, u8) {
        (self.0[8] >> 4, self.0[8] & 0xf)
    }

    pub fn serial(&self) -> u32 {
        u32::from_be_bytes([self.0[9], self.0[10], self.0[11], self.0[12]])
    }

    /// The year and the month.
    pub fn made(&self) -> (u16, u8) {
        let made = u16::from_be_bytes([self.0[13], self.0[14]]);
        (2000 + (made >> 4 & 0xff), (made & 0xf) as u8)
    }
}

#[derive(Clone, Copy)]
struct Started {
    /// It counts in blocks. The old ones, up to 2 GB, count in bytes.
    counts_blocks: bool,
    count: u32,
    pace: Pace,
    is_locked: bool,
    identity: Identity,
}

/// What the card was doing when a call was stopped or failed, and what has to be done about it before the next one.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Unfinished {
    Read,
    /// It was told to stop a long read, and can be busy with that.
    Stop,
    Write,
    WriteMany,
}

/// Why a call failed, for whoever repairs the firmware or wants to know whether it is the card.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cause {
    pub what: What,
    /// The number of the command that the specification has. None is that it was still busy with the one before.
    pub command: Option<u8>,
    /// What the card said last about it, if it said something.
    pub answer: Option<u8>,
    /// None is that it was not about one.
    pub block: Option<u32>,
    /// How often it was tried, at the speed at which it was given up.
    pub tries: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum What {
    /// Nothing that makes sense comes back.
    Silent,
    /// The bytes did not arrive as they were sent.
    Garbled,
    Refused,
    /// There is no such block. What the card says of its files is wrong.
    Beyond,
}

impl fmt::Display for Cause {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.command {
            Some(command) => write!(f, "CMD{command}")?,
            None => f.write_str("busy")?,
        }
        if let Some(block) = self.block {
            write!(f, " at block {block}")?;
        }
        f.write_str(match self.what {
            What::Silent => ": no answer",
            What::Garbled => ": it did not arrive whole",
            What::Refused => ": the card refused",
            What::Beyond => ": the card ends before it",
        })?;
        if let Some(answer) = self.answer {
            write!(f, ", it said {answer:#04x}")?;
        }
        write!(f, ", tries: {}", self.tries)
    }
}

/// What a try that failed leaves behind.
pub trait Reason: Copy + PartialEq {
    /// With what the card said last about it, if it said something.
    fn new(what: What, answer: Option<u8>) -> Self;
    /// The same, when it was about this command, and not about one that it already knows.
    fn of(self, command: u8) -> Self;
    fn what(self) -> What;
    fn cause(self, block: Option<u32>, tries: u32) -> Option<Cause>;
}

/// Enough to say it in a log.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Detail {
    what: What,
    command: Option<u8>,
    answer: Option<u8>,
}

impl Reason for Detail {
    fn new(what: What, answer: Option<u8>) -> Self {
        Self { what, command: None, answer }
    }

    fn of(self, command: u8) -> Self {
        Self { command: self.command.or(Some(command)), ..self }
    }

    fn what(self) -> What {
        self.what
    }

    fn cause(self, block: Option<u32>, tries: u32) -> Option<Cause> {
        let Self { what, command, answer } = self;
        Some(Cause { what, command, answer, block, tries })
    }
}

/// Only what decides whether to try again.
impl Reason for What {
    fn new(what: What, _: Option<u8>) -> Self {
        what
    }

    fn of(self, _: u8) -> Self {
        self
    }

    fn what(self) -> What {
        self
    }

    fn cause(self, _: Option<u32>, _: u32) -> Option<Cause> {
        None
    }
}

/// What went wrong with one try.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Trouble<R> {
    Failed(R),
    /// The slot is empty.
    Gone,
    /// Nobody waits for the call any more. It goes straight up from where it came, and says nothing about the card.
    Stopped,
}

impl<R: Reason> Trouble<R> {
    fn silent() -> Self {
        Self::Failed(R::new(What::Silent, None))
    }

    /// About a command that was taken, with what the card said later.
    fn said(what: What, answer: u8) -> Self {
        Self::Failed(R::new(what, Some(answer)))
    }

    fn of(self, command: u8) -> Self {
        match self {
            Self::Failed(reason) => Self::Failed(reason.of(command)),
            Self::Gone => Self::Gone,
            Self::Stopped => Self::Stopped,
        }
    }

    fn is(self, kind: What) -> bool {
        matches!(self, Self::Failed(reason) if reason.what() == kind)
    }
}

impl<R: Reason> From<Fault> for Trouble<R> {
    fn from(fault: Fault) -> Self {
        match fault {
            Fault::Gone => Self::Gone,
            Fault::Damaged => Self::Failed(R::new(What::Garbled, None)),
            Fault::Stopped => Self::Stopped,
        }
    }
}

/// How often something was tried, and what went wrong the last time.
#[derive(Clone, Copy)]
struct Tries<R> {
    count: u32,
    last: Option<Trouble<R>>,
}

impl<R> Tries<R> {
    const NONE: Self = Self { count: 0, last: None };
}

/// An SD card. It is [`Blocks`], and nothing works until [`Blocks::start`].
pub struct Card<S> {
    slot: S,
    started: Option<Started>,
    unfinished: Option<Unfinished>,
    /// What the slot heard last, since the card started.
    told: Option<Cause>,
}

const ONES: [u8; 64] = [0xff; 64];
/// A part of a block, sent as often as it takes. A whole one would only lie in the program.
const ZEROS: [u8; 64] = [0; 64];

const GO_IDLE: u8 = 0;
const SWITCH: u8 = 6;
const VOLTAGE: u8 = 8;
const LAYOUT: u8 = 9;
const IDENTITY: u8 = 10;
const STOP: u8 = 12;
const STATUS: u8 = 13;
const BLOCK_LENGTH: u8 = 16;
const READ: u8 = 17;
const READ_MANY: u8 = 18;
const WRITE: u8 = 24;
const WRITE_MANY: u8 = 25;
const START_UP: u8 = 41;
const SPECIAL: u8 = 55;
const CONDITIONS: u8 = 58;
const CHECKS: u8 = 59;

/// The bits of an answer.
const IDLE: u8 = 0x01;
const ILLEGAL: u8 = 0x04;
const NOT_RECEIVED: u8 = 0x08;

/// What goes before a block, and what ends a long write.
const DATA: u8 = 0xfe;
const DATA_OF_MANY: u8 = 0xfc;
const NO_MORE: u8 = 0xfd;

/// In microseconds. A card has 100 ms for a read, 500 ms for a write and 1 s to start, and slow ones take longer.
const READ_LIMIT: u32 = 300_000;
const BUSY_LIMIT: u32 = 1_000_000;
const START_LIMIT: u32 = 1_500_000;
const TRIES: u32 = 4;

/// How many blocks go in one command. The display waits for them, which is about 10 ms at 16 MHz, and for as long as a
/// card that reads needs to find them.
const RUN: u32 = 32;

/// What to write: these blocks, or one of zeros again and again.
#[derive(Clone, Copy)]
enum Source<'a> {
    These(&'a [Block]),
    Zeros(u32),
}

impl Source<'_> {
    fn len(&self) -> u32 {
        match self {
            Self::These(blocks) => blocks.len() as u32,
            Self::Zeros(count) => *count,
        }
    }

    /// None is one of zeros.
    fn get(&self, number: u32) -> Option<&Block> {
        match self {
            Self::These(blocks) => blocks.get(number as usize),
            Self::Zeros(_) => None,
        }
    }
}

/// The waits for a card that is busy, each longer than the one before.
struct Patience {
    waited: u32,
    step: u32,
}

impl Patience {
    const NEW: Self = Self { waited: 0, step: 20 };

    fn wait<S: Slot>(&mut self, slot: &mut S) -> Result<(), Trouble<S::Reason>> {
        if self.waited >= BUSY_LIMIT {
            return Err(Trouble::silent());
        }
        slot.wait(self.step)?;
        self.waited += self.step;
        self.step = (self.step * 2).min(1000);
        Ok(())
    }
}

/// What comes next in a write.
#[derive(Clone, Copy)]
enum Next {
    Order,
    /// Those before it are sent.
    Block(u32),
    Nothing,
}

impl<S: Slot> Card<S> {
    pub const fn new(slot: S) -> Self {
        Self { slot, started: None, unfinished: None, told: None }
    }

    /// Sends a command, and gives the first byte of the answer.
    fn command(line: &mut impl Line, index: u8, value: u32) -> Result<u8, Trouble<S::Reason>> {
        let [a, b, c, d] = value.to_be_bytes();
        let mut frame = [0xff, 0x40 | index, a, b, c, d, 0];
        frame[6] = crc7(&frame[1..6]) | 1;
        line.write(&frame)?;
        let mut byte = [0];
        if index == STOP {
            // This one comes in the middle of a block, and the byte after it is still of the block.
            line.read(&mut byte)?;
        }
        for _ in 0..10 {
            line.read(&mut byte)?;
            if byte[0] & 0x80 == 0 {
                return Ok(byte[0]);
            }
        }
        Err(Trouble::silent().of(index))
    }

    /// Sends a command that has to be taken without a complaint.
    fn order(line: &mut impl Line, index: u8, value: u32) -> Result<(), Trouble<S::Reason>> {
        let answer = Self::command(line, index, value)?;
        let what = match answer {
            0 => return Ok(()),
            // It started over by itself, as after a bad contact with the power.
            _ if answer & IDLE != 0 => What::Silent,
            _ if answer & NOT_RECEIVED != 0 => What::Garbled,
            _ => What::Refused,
        };
        Err(Trouble::said(what, answer).of(index))
    }

    /// Reads a block that the card is about to send, or one of the shorter ones about itself.
    fn receive(line: &mut impl Line, into: &mut [u8]) -> Result<(), Trouble<S::Reason>> {
        const STEP: u32 = 50;
        let (mut byte, mut quick, mut waited) = ([0xff], 32, 0);
        loop {
            line.read(&mut byte)?;
            match byte[0] {
                0xff if quick > 0 => quick -= 1,
                0xff if waited < READ_LIMIT => {
                    line.wait(STEP)?;
                    waited += STEP;
                }
                0xff => return Err(Trouble::silent()),
                DATA => break,
                // It says why it cannot, and all of the reasons are about this block.
                reason if reason & 0xf0 == 0 => return Err(Trouble::said(What::Refused, reason)),
                other => return Err(Trouble::said(What::Garbled, other)),
            }
        }
        line.read(into)?;
        let mut sum = [0; 2];
        line.read(&mut sum)?;
        if u16::from_be_bytes(sum) == crc16(into) { Ok(()) } else { Err(Trouble::from(Fault::Damaged)) }
    }

    /// Sends a block, or one of zeros, and gives whether the card took it.
    fn send(line: &mut impl Line, mark: u8, block: Option<&Block>) -> Result<(), Trouble<S::Reason>> {
        line.write(&[0xff, mark])?;
        let sum = match block {
            Some(block) => {
                line.write(block)?;
                crc16(block)
            }
            None => {
                for _ in 0..BLOCK / ZEROS.len() {
                    line.write(&ZEROS)?;
                }
                0
            }
        };
        line.write(&sum.to_be_bytes())?;
        let mut byte = [0xff];
        for _ in 0..8 {
            line.read(&mut byte)?;
            match byte[0] & 0x1f {
                0x1f => {}
                0x05 => return Ok(()),
                0x0d => return Err(Trouble::said(What::Refused, byte[0] & 0x1f)),
                _ => return Err(Trouble::said(What::Garbled, byte[0] & 0x1f)),
            }
        }
        Err(Trouble::silent())
    }

    /// Whether the card is done with what it got. It says that it is busy with zeros.
    fn is_ready(line: &mut impl Line) -> Result<bool, Trouble<S::Reason>> {
        for _ in 0..4 {
            let mut bytes = [0; 8];
            line.read(&mut bytes)?;
            match bytes[7] {
                0 => return Ok(false),
                0xff => return Ok(true),
                // It was done in the middle of this byte, or the wires are bad.
                _ => {}
            }
        }
        // It sends the rest of something that nobody wants anymore.
        Ok(true)
    }

    /// `None` until it started, and again once it is gone.
    pub fn identity(&self) -> Option<Identity> {
        self.started.map(|started| started.identity)
    }

    fn wake_up(&mut self) -> Result<Started, Trouble<S::Reason>> {
        self.slot.wait(1000)?;
        self.slot.wake()?;
        if !self.go_idle(2)? {
            // It may still be in the middle of what it did before the device started over.
            self.clear(Pace::Slow, Unfinished::WriteMany)?;
            if !self.go_idle(8)? {
                return Err(Trouble::silent().of(GO_IDLE));
            }
        }
        let is_new = {
            let turn = &mut self.slot.turn()?;
            let line = &mut turn.select(Pace::Slow);
            Self::command(line, CHECKS, 1)?;
            // 3.3 V, and a pattern that has to come back. The first cards do not know the question.
            if Self::command(line, VOLTAGE, 0x1aa)? & ILLEGAL != 0 {
                false
            } else {
                let mut answer = [0; 4];
                line.read(&mut answer)?;
                if answer[2] & 0xf != 1 || answer[3] != 0xaa {
                    return Err(Trouble::said(What::Garbled, answer[3]).of(VOLTAGE));
                }
                true
            }
        };
        let (mut waited, mut step) = (0, 1000);
        // Whoever knows the question before also hears that we can count in blocks.
        let mut offer = if is_new { 0x4000_0000 } else { 0 };
        loop {
            let answer = {
                let turn = &mut self.slot.turn()?;
                let line = &mut turn.select(Pace::Slow);
                Self::command(line, SPECIAL, 0)?;
                Self::command(line, START_UP, offer)?
            };
            match answer {
                0 => break,
                // Upstream asks again without that, for cards which refuse to hear it.
                _ if answer & ILLEGAL != 0 && offer != 0 => offer = 0,
                _ if answer & ILLEGAL != 0 => return Err(Trouble::said(What::Refused, answer).of(START_UP)),
                _ if waited >= START_LIMIT => return Err(Trouble::said(What::Silent, answer).of(START_UP)),
                _ => {}
            }
            self.slot.wait(step)?;
            waited += step;
            step = (step * 2).min(20_000);
        }
        let mut conditions = [0; 4];
        if is_new {
            let turn = &mut self.slot.turn()?;
            let line = &mut turn.select(Pace::Slow);
            Self::order(line, CONDITIONS, 0)?;
            line.read(&mut conditions)?;
        }
        let counts_blocks = conditions[0] & 0x40 != 0;
        if !counts_blocks {
            Self::order(&mut self.slot.turn()?.select(Pace::Slow), BLOCK_LENGTH, BLOCK as u32)?;
        }
        let (mut layout, mut identity) = ([0; 16], [0; 16]);
        for (index, into) in [(LAYOUT, &mut layout), (IDENTITY, &mut identity)] {
            self.ask(index, 0, into)?;
        }
        let count = capacity(&layout).ok_or(Trouble::said(What::Refused, layout[0]).of(LAYOUT))?;
        let pace = if bits(&layout, SWITCHES, 1) == 1 { self.speed_up()? } else { Pace::Fast };
        // Bits 13 and 12: for good, or for now (5.3.2, PERM_WRITE_PROTECT and TMP_WRITE_PROTECT).
        let is_locked = layout[14] & 0x30 != 0;
        Ok(Started { counts_blocks, count, pace, is_locked, identity: Identity(identity) })
    }

    /// Asks the card something about itself.
    fn ask(&mut self, index: u8, value: u32, into: &mut [u8]) -> Result<(), Trouble<S::Reason>> {
        let turn = &mut self.slot.turn()?;
        let line = &mut turn.select(Pace::Fast);
        Self::order(line, index, value)?;
        Self::receive(line, into).map_err(|trouble| trouble.of(index))
    }

    /// Asks for the faster of the two speeds, and leaves everything else as it is (4.3.10). A card that says nothing
    /// about it goes on at the speed that every card has.
    fn speed_up(&mut self) -> Result<Pace, Trouble<S::Reason>> {
        let mut answer = [0; 64];
        match self.ask(SWITCH, 0x80ff_fff1, &mut answer) {
            // It counts from eight clocks after the answer, which are over when the card is let go.
            Ok(()) if answer[16] & 0xf == 1 => Ok(Pace::High),
            Ok(()) => Ok(Pace::Fast),
            Err(Trouble::Stopped) => Err(Trouble::Stopped),
            Err(_) => {
                self.unfinished = Some(Unfinished::Read);
                Ok(Pace::Fast)
            }
        }
    }

    fn go_idle(&mut self, tries: u32) -> Result<bool, Trouble<S::Reason>> {
        for _ in 0..tries {
            match Self::command(&mut self.slot.turn()?.select(Pace::Slow), GO_IDLE, 0) {
                Ok(IDLE) => return Ok(true),
                Err(Trouble::Stopped) => return Err(Trouble::Stopped),
                _ => {}
            }
            match self.slot.wait(1000) {
                Ok(()) => {}
                Err(Fault::Stopped) => return Err(Trouble::Stopped),
                Err(_) => break,
            }
        }
        Ok(false)
    }

    /// Starts the card, and tries again without power in between if that does not work.
    fn begin(&mut self) -> Result<Started, Fault> {
        let mut tries = Tries::NONE;
        loop {
            if tries.count > 0 {
                self.slot.power_cycle()?;
            }
            let trouble = match self.wake_up() {
                Ok(started) => return Ok(started),
                Err(Trouble::Stopped) => return Err(Fault::Stopped),
                Err(trouble) => trouble,
            };
            tries = Tries { count: tries.count + 1, last: Some(trouble) };
            // Nobody is there, and asking more would only make a person wait.
            let is_away = trouble == Trouble::Gone || trouble.is(What::Silent);
            if trouble == Trouble::Gone || is_away && tries.count > 1 || tries.count == TRIES {
                self.tell(tries, None);
                return Err(if is_away { Fault::Gone } else { Fault::Damaged });
            }
        }
    }

    /// Says why a call failed, unless it was said already.
    fn tell(&mut self, tries: Tries<S::Reason>, block: Option<u32>) {
        if let Some(Trouble::Failed(reason)) = tries.last
            && let Some(cause) = reason.cause(block, tries.count)
            && self.told.replace(cause) != Some(cause)
        {
            self.slot.went_wrong(cause);
        }
    }

    /// Waits until the card is done with what it got. Others can use the bus meanwhile. It is for a card that is in the
    /// middle of nothing, because it is let go at the end.
    fn until_ready(&mut self, pace: Pace) -> Result<(), Trouble<S::Reason>> {
        let mut patience = Patience::NEW;
        while !Self::is_ready(&mut self.slot.turn()?.select(pace))? {
            patience.wait(&mut self.slot)?;
        }
        Ok(())
    }

    /// Leads the card out of whatever it is in the middle of.
    fn clear(&mut self, pace: Pace, unfinished: Unfinished) -> Result<(), Trouble<S::Reason>> {
        // In the middle of a read it is not busy, and zeros are what it reads.
        if unfinished != Unfinished::Read {
            self.until_ready(pace)?;
        }
        {
            let turn = &mut self.slot.turn()?;
            let line = &mut turn.select(pace);
            // The rest of the block that was on its way. The card counts it, sees that the sum is wrong, and drops it.
            for _ in 0..9 {
                line.write(&ONES)?;
            }
            if matches!(unfinished, Unfinished::Write | Unfinished::WriteMany) {
                // Or it was still waiting for the block. Then it gets one, also with a wrong sum.
                line.write(&[if unfinished == Unfinished::Write { DATA } else { DATA_OF_MANY }])?;
                for _ in 0..8 {
                    line.write(&ONES)?;
                }
                line.write(&[0, 0, 0xff, 0xff])?;
            }
            if unfinished != Unfinished::Write {
                // After a block with a wrong sum, a long write ends with this too, and not with the mark that it has
                // for its end (7.3.3.1). When there is nothing to stop, the card says so, and that is fine.
                _ = Self::command(line, STOP, 0);
            }
        }
        self.until_ready(pace)
    }

    fn status(&mut self, pace: Pace) -> Result<(), Trouble<S::Reason>> {
        let turn = &mut self.slot.turn()?;
        let line = &mut turn.select(pace);
        let first = Self::order(line, STATUS, 0);
        let mut second = [0];
        line.read(&mut second)?;
        first?;
        match second[0] {
            0 => Ok(()),
            // Every error at once is what the wire has when the card was pulled out between the two.
            0xff => Err(Trouble::said(What::Silent, 0xff).of(STATUS)),
            errors => Err(Trouble::said(What::Refused, errors).of(STATUS)),
        }
    }

    /// Gets the card ready for the next command, which is about this block and may have been tried before.
    fn ready(&mut self, tries: Tries<S::Reason>, block: u32) -> Result<Started, Fault> {
        let started = self.started.ok_or(Fault::Gone)?;
        let Some(unfinished) = self.unfinished else { return Ok(started) };
        let mut waited = 0;
        let last = loop {
            let mut cleared = self.clear(started.pace, unfinished);
            // The first answer can be about what was cut short.
            if cleared.is_ok() && self.status(started.pace).is_err() {
                cleared = self.status(started.pace);
            }
            let trouble = match cleared {
                Ok(()) => {
                    self.unfinished = None;
                    return Ok(started);
                }
                // It is as unfinished as before.
                Err(Trouble::Stopped) => return Err(Fault::Stopped),
                Err(trouble) => trouble,
            };
            // A card can still be looking for the block that nobody wants anymore, and it may hear nothing until it
            // sent that.
            const STEP: u32 = 10_000;
            if unfinished != Unfinished::Read || waited >= READ_LIMIT {
                break trouble;
            }
            match self.slot.wait(STEP) {
                Ok(()) => waited += STEP,
                Err(Fault::Stopped) => return Err(Fault::Stopped),
                Err(_) => break trouble,
            }
        };
        self.unfinished = None;
        // Only a card that lost its power has to start again. It may be another one, or have been in another device,
        // so what we know of its files no longer counts, and starting it is for who mounts it.
        self.started = None;
        if last != Trouble::Gone {
            // What it did not get over says more than that it did not.
            let last = tries.last.unwrap_or(last);
            self.tell(Tries { count: tries.count.max(1), last: Some(last) }, Some(block));
        }
        Err(Fault::Gone)
    }

    /// Reads as many blocks as go well, and counts them.
    fn read_run<'b>(
        &mut self,
        (pace, at): (Pace, u32),
        into: impl ExactSizeIterator<Item = &'b mut Block>,
        done: &mut u32,
    ) -> Result<(), Trouble<S::Reason>> {
        let is_many = into.len() > 1;
        let index = if is_many { READ_MANY } else { READ };
        self.unfinished = Some(Unfinished::Read);
        {
            let turn = &mut self.slot.turn()?;
            let line = &mut turn.select(pace);
            Self::order(line, index, at)?;
            for block in into {
                Self::receive(line, block).map_err(|trouble| trouble.of(index))?;
                *done += 1;
            }
            if is_many {
                self.unfinished = Some(Unfinished::Stop);
                // Past the last block of a card some complain here, and what was read is still right.
                Self::command(line, STOP, 0)?;
            }
        }
        if is_many {
            self.until_ready(pace).map_err(|trouble| trouble.of(STOP))?;
        }
        self.unfinished = None;
        Ok(())
    }

    fn write_run(
        &mut self,
        (pace, at): (Pace, u32),
        from: Source<'_>,
        range: Range<u32>,
        done: &mut u32,
    ) -> Result<(), Trouble<S::Reason>> {
        let is_many = range.len() > 1;
        let index = if is_many { WRITE_MANY } else { WRITE };
        self.unfinished = Some(if is_many { Unfinished::WriteMany } else { Unfinished::Write });
        let (mut next, mut patience) = (Next::Order, Patience::NEW);
        'write: loop {
            {
                let turn = &mut self.slot.turn()?;
                let line = &mut turn.select(pace);
                // As long as the card keeps up, it stays selected.
                while Self::is_ready(line)? {
                    patience = Patience::NEW;
                    if let Next::Block(number) = next {
                        *done = number;
                    }
                    next = match next {
                        Next::Order => {
                            Self::order(line, index, at)?;
                            Next::Block(range.start)
                        }
                        Next::Block(number) if number < range.end => {
                            let mark = if is_many { DATA_OF_MANY } else { DATA };
                            let sent = Self::send(line, mark, from.get(number));
                            sent.map_err(|trouble| trouble.of(index))?;
                            Next::Block(number + 1)
                        }
                        Next::Block(_) if is_many => {
                            line.write(&[NO_MORE, 0xff])?;
                            Next::Nothing
                        }
                        Next::Block(_) | Next::Nothing => break 'write,
                    };
                }
            }
            patience.wait(&mut self.slot).map_err(|trouble| trouble.of(index))?;
        }
        self.unfinished = None;
        // Taking a block is one thing, and having it is another. The card does not say which one it lost.
        self.status(pace).inspect_err(|_| *done = range.start)
    }

    fn address(started: &Started, block: u32) -> u32 {
        if started.counts_blocks { block } else { block * BLOCK as u32 }
    }

    fn write_all(&mut self, first: u32, from: Source<'_>) -> Result<(), Fault> {
        let (mut done, mut tries) = (0, Tries::NONE);
        while done < from.len() {
            let started = self.ready(tries, first + done)?;
            self.check(&started, first, from.len(), WRITE)?;
            let (at, range) = (Self::address(&started, first + done), done..from.len().min(done + RUN));
            if let Err(trouble) = self.write_run((started.pace, at), from, range, &mut done) {
                self.bear(trouble, &mut tries, first + done)?;
            }
        }
        Ok(())
    }

    fn check(&mut self, started: &Started, first: u32, count: u32, index: u8) -> Result<(), Fault> {
        if first.checked_add(count).is_some_and(|end| end <= started.count) {
            return Ok(());
        }
        let last = Trouble::Failed(S::Reason::new(What::Beyond, None).of(index));
        self.tell(Tries { count: 0, last: Some(last) }, Some(first));
        Err(Fault::Damaged)
    }

    /// Whether to try again after some trouble with a block.
    fn bear(&mut self, trouble: Trouble<S::Reason>, tries: &mut Tries<S::Reason>, block: u32) -> Result<(), Fault> {
        if trouble == Trouble::Stopped {
            return Err(Fault::Stopped);
        }
        tries.last = Some(trouble);
        // The wires can be the reason for anything that goes wrong at the higher speed.
        if let Some(started) = &mut self.started
            && started.pace == Pace::High
        {
            started.pace = Pace::Fast;
            return Ok(());
        }
        tries.count += 1;
        if !trouble.is(What::Refused) && tries.count < TRIES {
            return Ok(());
        }
        // What comes from a card that is on its way out says nothing about the card.
        self.slot.wait(0)?;
        self.tell(*tries, Some(block));
        Err(Fault::Damaged)
    }
}

impl<S: Slot> Blocks for Card<S> {
    const IS_SHARED: bool = S::IS_SHARED;

    fn run<T>(work: impl FnOnce() -> T) -> impl Future<Output = T> {
        S::run(work)
    }

    fn start(&mut self) -> Result<(), Fault> {
        (self.started, self.unfinished) = (None, None);
        self.started = Some(self.begin()?);
        self.told = None;
        Ok(())
    }

    fn count(&self) -> u32 {
        self.started.map_or(0, |started| started.count)
    }

    fn is_locked(&self) -> bool {
        self.started.is_some_and(|started| started.is_locked)
    }

    fn read(&mut self, first: u32, into: &mut [Block]) -> Result<(), Fault> {
        let (mut done, mut tries) = (0, Tries::NONE);
        while (done as usize) < into.len() {
            let started = self.ready(tries, first + done)?;
            self.check(&started, first, into.len() as u32, READ)?;
            let at = Self::address(&started, first + done);
            let rest = into[done as usize..].iter_mut().take(RUN as usize);
            if let Err(trouble) = self.read_run((started.pace, at), rest, &mut done) {
                self.bear(trouble, &mut tries, first + done)?;
            }
        }
        Ok(())
    }

    fn write(&mut self, first: u32, from: &[Block]) -> Result<(), Fault> {
        self.write_all(first, Source::These(from))
    }

    fn zero(&mut self, first: u32, count: u32) -> Result<(), Fault> {
        self.write_all(first, Source::Zeros(count))
    }
}

/// Whether the card has the command that switches its speed, among the classes of commands that it lists.
const SWITCHES: usize = 94;

/// Some bits in the middle of a layout, counted from the last one, as the specification does.
fn bits(layout: &[u8; 16], from: usize, count: usize) -> u32 {
    (from..from + count).rev().fold(0, |value, bit| value << 1 | u32::from(layout[15 - bit / 8] >> (bit % 8) & 1))
}

/// How many blocks a card has, from what it says about its layout.
fn capacity(layout: &[u8; 16]) -> Option<u32> {
    let bits = |from, count| bits(layout, from, count);
    match bits(126, 2) {
        // In blocks from the start: the bytes of a card of 4 GB are one too many for the number.
        0 => Some((bits(62, 12) + 1) << (bits(47, 3) + 2 + bits(80, 4).checked_sub(9)?)),
        1 => (bits(48, 22) + 1).checked_mul(1024),
        _ => None,
    }
}

/// Already in its place, with the bit after it still 0.
fn crc7(bytes: &[u8]) -> u8 {
    bytes
        .iter()
        .fold(0, |sum, byte| (0..8).fold(sum ^ byte, |sum, _| sum << 1 ^ if sum & 0x80 != 0 { 0x12 } else { 0 }))
}

/// It runs over every byte that comes or goes, so it has the larger table.
fn crc16(bytes: &[u8]) -> u16 {
    const SUMS: [u16; 256] = {
        let mut sums = [0; 256];
        let mut n = 0;
        while n < 256 * 8 {
            let sum = if n < 256 { (n as u16) << 8 } else { sums[n % 256] };
            sums[n % 256] = sum << 1 ^ if sum & 0x8000 != 0 { 0x1021 } else { 0 };
            n += 1;
        }
        sums
    };
    bytes.iter().fold(0, |sum, byte| sum << 8 ^ SUMS[usize::from((sum >> 8) as u8 ^ byte)])
}
