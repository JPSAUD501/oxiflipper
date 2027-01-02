// SPDX-License-Identifier: GPL-3.0-only

//! An SD card over SPI: how it starts, and how its blocks come and go.
//!
//! It asks the card to check what it receives, and checks what it gets, so a bad contact is a retry and not a file
//! with wrong bytes. This follows the "Physical Layer Simplified Specification" of the SD Association, chapter 7.
//!
//! A function that gives `None` leaves the reason in the [`Card`]. Only the ones at the end, which try again, look at it.

use core::{
    fmt,
    ops::{Deref, DerefMut},
};

use crate::blocks::{BLOCK, Block, Blocks, Fault};

/// Where the card is plugged in: the bus, which others can use too, and the power.
///
/// Its functions come back when what they wait for is there. Once one of them gives [`Fault::Stopped`], all that wait give
/// it, until the call of the storage ends.
pub trait Slot {
    /// It is [`Blocks::IS_SHARED`].
    const IS_SHARED: bool = true;

    /// It is [`Blocks::run`].
    fn run(work: &mut dyn FnMut()) -> impl Future<Output = ()> {
        async { work() }
    }

    /// Waits for the bus, and has it and the card selected until [`Slot::let_go`], which comes after every one that did not
    /// fail.
    ///
    /// A card has to stay selected from a command to the end of its data, or it may forget what it was doing. The one time
    /// that it does not have to is while it is busy with what it got, and then it is let go, for others to use the bus.
    fn select(&mut self, pace: Pace) -> Result<(), Fault>;
    /// That can be in the middle of a transfer. The card only stops driving its data line eight clocks after this, so they
    /// are given before anyone else reads from the bus.
    fn let_go(&mut self);
    /// Only while the card is selected.
    fn write(&mut self, bytes: &[u8]) -> Result<(), Fault>;
    /// The same. It sends ones while it reads, which is what a card takes for silence.
    fn read(&mut self, into: &mut [u8]) -> Result<(), Fault>;
    /// Gives at least 74 clocks at the slow pace, with the card not selected. A card needs them to wake up.
    fn wake(&mut self) -> Result<(), Fault>;
    /// Takes the power from the card for as long as it needs to forget everything, where the hardware can do that.
    fn power_cycle(&mut self) -> Result<(), Fault>;
    /// Waits, and others can use the bus unless the card is selected. It is [`Fault::Gone`] when the slot can tell that no
    /// card is in it.
    fn wait(&mut self, micros: u32) -> Result<(), Fault>;
    /// Hears why a call failed, for a log. It is once for a call, and not again for the next ones that fail in the same
    /// way. A slot that is empty is no failure.
    fn went_wrong(&mut self, cause: &Cause);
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

/// What the card was doing when a call was stopped or failed, and what has to be done about it before the next one.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Unfinished {
    Nothing,
    Read,
    /// It was told to stop a long read, and can be busy with that.
    Stop,
    Write,
    WriteMany,
}

/// An SD card. It is [`Blocks`], and nothing works until [`Blocks::start`].
pub struct Card<S> {
    /// How many blocks it has, and 0 until it started.
    count: u32,
    pace: Pace,
    /// The old ones, up to 2 GB, count in bytes.
    counts_blocks: bool,
    is_locked: bool,
    unfinished: Unfinished,
    /// Why the last function that gave `None` did. When it is [`Fault::Damaged`], the cause says more.
    fault: Fault,
    /// How often the block was tried that a call is about.
    tries: u32,
    cause: Cause,
    /// What the slot heard last, since the card started.
    told: Option<Cause>,
    identity: Identity,
    slot: S,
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

/// What comes next in a write.
#[derive(Clone, Copy)]
enum Next {
    Order,
    /// Those before it are sent.
    Block(u32),
    Nothing,
}

/// The card, selected until this is dropped.
struct Selected<'a, S: Slot>(&'a mut Card<S>);

impl<S: Slot> Deref for Selected<'_, S> {
    type Target = Card<S>;

    fn deref(&self) -> &Card<S> {
        self.0
    }
}

impl<S: Slot> DerefMut for Selected<'_, S> {
    fn deref_mut(&mut self) -> &mut Card<S> {
        self.0
    }
}

impl<S: Slot> Drop for Selected<'_, S> {
    fn drop(&mut self) {
        self.slot.let_go();
    }
}

/// What is said on the wires.
impl<S: Slot> Selected<'_, S> {
    fn write(&mut self, bytes: &[u8]) -> Option<()> {
        let result = self.slot.write(bytes);
        self.did(result)
    }

    fn read(&mut self, into: &mut [u8]) -> Option<()> {
        let result = self.slot.read(into);
        self.did(result)
    }

    fn byte(&mut self) -> Option<u8> {
        let mut byte = [0];
        self.read(&mut byte)?;
        Some(byte[0])
    }

    /// Sends a command, and gives the first byte of the answer.
    #[inline(never)]
    fn command(&mut self, index: u8, value: u32) -> Option<u8> {
        self.cause.command = Some(index);
        let [a, b, c, d] = value.to_be_bytes();
        let mut frame = [0xff, 0x40 | index, a, b, c, d, 0];
        frame[6] = crc7(&frame[1..6]) | 1;
        self.write(&frame)?;
        if index == STOP {
            // This one comes in the middle of a block, and the byte after it is still of the block.
            self.byte()?;
        }
        for _ in 0..10 {
            let answer = self.byte()?;
            if answer & 0x80 == 0 {
                return Some(answer);
            }
        }
        self.no(What::Silent, None)
    }

    /// The same for one that has to be taken without a complaint.
    fn order(&mut self, index: u8, value: u32) -> Option<()> {
        let answer = self.command(index, value)?;
        self.is_taken(answer)
    }

    /// Reads a block that the card is about to send, or one of the shorter ones about itself.
    #[inline(never)]
    fn receive(&mut self, into: &mut [u8]) -> Option<()> {
        const STEP: u32 = 50;
        let (mut quick, mut waited) = (32, 0);
        loop {
            match self.byte()? {
                0xff if quick > 0 => quick -= 1,
                0xff if waited < READ_LIMIT => {
                    let result = self.slot.wait(STEP);
                    self.did(result)?;
                    waited += STEP;
                }
                0xff => return self.no(What::Silent, None),
                DATA => break,
                // It says why it cannot, and all of the reasons are about this block.
                reason if reason & 0xf0 == 0 => return self.no(What::Refused, Some(reason)),
                other => return self.no(What::Garbled, Some(other)),
            }
        }
        self.read(into)?;
        let mut sum = [0; 2];
        self.read(&mut sum)?;
        if u16::from_be_bytes(sum) == crc16(into) { Some(()) } else { self.no(What::Garbled, None) }
    }

    /// Sends a block, or one of zeros, and waits for the card to take it.
    fn send(&mut self, mark: u8, block: Option<&Block>) -> Option<()> {
        self.write(&[0xff, mark])?;
        let mut sum = 0;
        if let Some(block) = block {
            self.write(block)?;
            sum = crc16(block);
        } else {
            for _ in 0..BLOCK / ZEROS.len() {
                self.write(&ZEROS)?;
            }
        }
        self.write(&sum.to_be_bytes())?;
        for _ in 0..8 {
            match self.byte()? & 0x1f {
                0x1f => {}
                0x05 => return Some(()),
                0x0d => return self.no(What::Refused, Some(0x0d)),
                other => return self.no(What::Garbled, Some(other)),
            }
        }
        self.no(What::Silent, None)
    }

    /// Whether the card is done with what it got. It says that it is busy with zeros.
    #[inline(never)]
    fn is_ready(&mut self) -> Option<bool> {
        for _ in 0..4 {
            let mut bytes = [0; 8];
            self.read(&mut bytes)?;
            // If it is neither, the card was done in the middle of this byte, or the wires are bad.
            if matches!(bytes[7], 0 | 0xff) {
                return Some(bytes[7] != 0);
            }
        }
        // It sends the rest of something that nobody wants anymore.
        Some(true)
    }
}

impl<S: Slot> Card<S> {
    pub const fn new(slot: S) -> Self {
        Self {
            count: 0,
            pace: Pace::Slow,
            counts_blocks: false,
            is_locked: false,
            unfinished: Unfinished::Nothing,
            fault: Fault::Gone,
            tries: 0,
            cause: Cause { what: What::Silent, command: None, answer: None, block: None, tries: 0 },
            told: None,
            identity: Identity([0; 16]),
            slot,
        }
    }

    /// Waits with the card as it is, for so many microseconds.
    pub fn pause(&mut self, micros: u32) -> Result<(), Fault> {
        self.slot.wait(micros)
    }

    /// `None` until it started, and again once it is gone.
    pub fn identity(&self) -> Option<Identity> {
        (self.count > 0).then_some(self.identity)
    }

    /// Something is wrong, and this is what the card said about it, if it said something.
    fn no<T>(&mut self, what: What, answer: Option<u8>) -> Option<T> {
        self.fault = Fault::Damaged;
        (self.cause.what, self.cause.answer) = (what, answer);
        None
    }

    fn did<T>(&mut self, result: Result<T, Fault>) -> Option<T> {
        match result {
            Ok(value) => Some(value),
            Err(fault) => {
                _ = self.no::<T>(What::Garbled, None);
                self.fault = fault;
                None
            }
        }
    }

    fn was(&self, what: What) -> bool {
        self.fault == Fault::Damaged && self.cause.what == what
    }

    #[inline(never)]
    fn select(&mut self) -> Option<Selected<'_, S>> {
        let result = self.slot.select(self.pace);
        self.did(result)?;
        Some(Selected(self))
    }

    fn is_taken(&mut self, answer: u8) -> Option<()> {
        let what = match answer {
            0 => return Some(()),
            // It started over by itself, as after a bad contact with the power.
            _ if answer & IDLE != 0 => What::Silent,
            _ if answer & NOT_RECEIVED != 0 => What::Garbled,
            _ => What::Refused,
        };
        self.no(what, Some(answer))
    }

    /// Sends a command on its own, gives the first byte of its answer, and reads what comes right after it.
    #[inline(never)]
    fn ask(&mut self, index: u8, value: u32, more: &mut [u8]) -> Option<u8> {
        let mut card = self.select()?;
        let answer = card.command(index, value)?;
        card.read(more)?;
        Some(answer)
    }

    /// Asks the card something about itself, which comes as a block does.
    #[inline(never)]
    fn look_up(&mut self, index: u8, value: u32, into: &mut [u8]) -> Option<()> {
        let mut card = self.select()?;
        card.order(index, value)?;
        card.receive(into)
    }

    /// Waits, each time longer than the one before.
    fn linger(&mut self, waited: &mut u32, first: u32, most: u32) -> Option<()> {
        let step = (*waited + first).min(most);
        let result = self.slot.wait(step);
        *waited += step;
        self.did(result)
    }

    /// The same for a card that is busy, which others can use the bus beside.
    fn bear_with(&mut self, waited: &mut u32) -> Option<()> {
        if *waited >= BUSY_LIMIT { self.no(What::Silent, None) } else { self.linger(waited, 20, 1000) }
    }

    /// Waits until the card is done with what it got. It is for a card that is in the middle of nothing, because it is let
    /// go at the end.
    #[inline(never)]
    fn until_ready(&mut self) -> Option<()> {
        let mut waited = 0;
        while !self.select()?.is_ready()? {
            self.bear_with(&mut waited)?;
        }
        Some(())
    }

    fn wake_up(&mut self) -> Option<()> {
        (self.count, self.pace, self.cause.command) = (0, Pace::Slow, None);
        let result = self.slot.wait(1000).and_then(|()| self.slot.wake());
        self.did(result)?;
        if !self.go_idle(2)? {
            // It may still be in the middle of what it did before the device started over.
            self.unfinished = Unfinished::WriteMany;
            self.clear()?;
            if !self.go_idle(8)? {
                return self.no(What::Silent, None);
            }
        }
        self.unfinished = Unfinished::Nothing;
        self.ask(CHECKS, 1, &mut [])?;
        // 3.3 V, and a pattern that has to come back. The first cards do not know the question.
        let mut more = [0; 4];
        let is_new = self.ask(VOLTAGE, 0x1aa, &mut more)? & ILLEGAL == 0;
        if is_new && (more[2] & 0xf != 1 || more[3] != 0xaa) {
            return self.no(What::Garbled, Some(more[3]));
        }
        let mut waited = 0;
        // Whoever knows the question before also hears that we can count in blocks.
        let mut offer = if is_new { 0x4000_0000 } else { 0 };
        loop {
            self.ask(SPECIAL, 0, &mut [])?;
            let answer = self.ask(START_UP, offer, &mut [])?;
            if answer == 0 {
                break;
            }
            if answer & ILLEGAL != 0 {
                if offer == 0 {
                    return self.no(What::Refused, Some(answer));
                }
                // Upstream asks again without that, for cards which refuse to hear it.
                offer = 0;
            } else if waited >= START_LIMIT {
                return self.no(What::Silent, Some(answer));
            }
            self.linger(&mut waited, 1000, 20_000)?;
        }
        self.counts_blocks = false;
        if is_new {
            let answer = self.ask(CONDITIONS, 0, &mut more)?;
            self.is_taken(answer)?;
            self.counts_blocks = more[0] & 0x40 != 0;
        }
        if !self.counts_blocks {
            let answer = self.ask(BLOCK_LENGTH, BLOCK as u32, &mut [])?;
            self.is_taken(answer)?;
        }
        self.pace = Pace::Fast;
        let mut answer = [0; 64];
        self.look_up(IDENTITY, 0, &mut answer[..16])?;
        self.identity.0.copy_from_slice(&answer[..16]);
        self.look_up(LAYOUT, 0, &mut answer[..16])?;
        let count = capacity(&answer);
        if count == 0 {
            return self.no(What::Refused, Some(answer[0]));
        }
        // Bits 13 and 12: for good, or for now (5.3.2, PERM_WRITE_PROTECT and TMP_WRITE_PROTECT).
        self.is_locked = answer[14] & 0x30 != 0;
        // Bit 94: among the classes of commands that it knows is the one that switches its speed.
        if answer[4] & 0x40 != 0 {
            // For the faster of the two speeds, and everything else as it is (4.3.10). It counts from eight clocks after the
            // answer, which are over when the card is let go.
            if self.look_up(SWITCH, 0x80ff_fff1, &mut answer).is_some() {
                if answer[16] & 0xf == 1 {
                    self.pace = Pace::High;
                }
            } else if self.fault == Fault::Stopped {
                return None;
            } else {
                // One that says nothing about it goes on at the speed that every card has.
                self.unfinished = Unfinished::Read;
            }
        }
        self.count = count;
        Some(())
    }

    fn go_idle(&mut self, tries: u32) -> Option<bool> {
        for _ in 0..tries {
            if self.ask(GO_IDLE, 0, &mut []) == Some(IDLE) {
                return Some(true);
            }
            let result = self.slot.wait(1000);
            if self.did(result).is_none() {
                return if self.fault == Fault::Stopped { None } else { Some(false) };
            }
        }
        Some(false)
    }

    /// Says why a call failed, unless it was said already.
    fn tell(&mut self, block: Option<u32>) {
        if self.fault == Fault::Damaged {
            (self.cause.block, self.cause.tries) = (block, self.tries);
            if self.told != Some(self.cause) {
                self.told = Some(self.cause);
                self.slot.went_wrong(&self.cause);
            }
        }
    }

    /// Leads the card out of whatever it is in the middle of.
    #[inline(never)]
    fn clear(&mut self) -> Option<()> {
        let unfinished = self.unfinished;
        self.cause.command = None;
        // In the middle of a read it is not busy, and zeros are what it reads.
        if unfinished != Unfinished::Read {
            self.until_ready()?;
        }
        {
            let mut card = self.select()?;
            // The rest of the block that was on its way. The card counts it, sees that the sum is wrong, and drops it.
            for _ in 0..9 {
                card.write(&ONES)?;
            }
            if matches!(unfinished, Unfinished::Write | Unfinished::WriteMany) {
                // Or it was still waiting for the block. Then it gets one, also with a wrong sum.
                card.write(&[if unfinished == Unfinished::Write { DATA } else { DATA_OF_MANY }])?;
                for _ in 0..8 {
                    card.write(&ONES)?;
                }
                card.write(&[0, 0, 0xff, 0xff])?;
            }
            if unfinished != Unfinished::Write {
                // After a block with a wrong sum, a long write ends with this too, and not with the mark that it has
                // for its end (7.3.3.1). When there is nothing to stop, the card says so, and that is fine.
                _ = card.command(STOP, 0);
            }
        }
        self.until_ready()
    }

    #[inline(never)]
    fn status(&mut self) -> Option<()> {
        let mut second = [0];
        let first = self.ask(STATUS, 0, &mut second)?;
        self.is_taken(first)?;
        match second[0] {
            0 => Some(()),
            // Every error at once is what the wire has when the card was pulled out between the two.
            0xff => self.no(What::Silent, Some(0xff)),
            errors => self.no(What::Refused, Some(errors)),
        }
    }

    /// Gets the card ready for the next command, which is about this block and may have been tried before.
    fn ready(&mut self, block: u32) -> Result<(), Fault> {
        if self.count == 0 {
            return Err(Fault::Gone);
        }
        if self.unfinished == Unfinished::Nothing {
            return Ok(());
        }
        let (was, cause) = (self.fault, self.cause);
        let mut waited = 0;
        loop {
            // The first answer can be about what was cut short.
            if self.clear().is_some() && (self.status().is_some() || self.status().is_some()) {
                self.unfinished = Unfinished::Nothing;
                return Ok(());
            }
            if self.fault == Fault::Stopped {
                // It is as unfinished as before.
                return Err(Fault::Stopped);
            }
            // A card can still be looking for the block that nobody wants anymore, and it may hear nothing until it
            // sent that.
            const STEP: u32 = 10_000;
            if self.unfinished != Unfinished::Read || waited >= READ_LIMIT {
                break;
            }
            match self.slot.wait(STEP) {
                Ok(()) => waited += STEP,
                Err(Fault::Stopped) => return Err(Fault::Stopped),
                Err(_) => break,
            }
        }
        // Only a card that lost its power has to start again. It may be another one, or have been in another device,
        // so what we know of its files no longer counts, and starting it is for who mounts it.
        (self.count, self.unfinished) = (0, Unfinished::Nothing);
        if self.fault != Fault::Gone {
            // What it did not get over says more than that it did not.
            if was != Fault::Stopped {
                (self.fault, self.cause) = (was, cause);
            }
            self.tries = self.tries.max(1);
            self.tell(Some(block));
        }
        Err(Fault::Gone)
    }

    /// Reads as many blocks as go well, and counts them.
    fn read_run(&mut self, at: u32, into: &mut [Block], done: &mut u32) -> Option<()> {
        let is_many = into.len() > 1;
        self.unfinished = Unfinished::Read;
        {
            let mut card = self.select()?;
            card.order(if is_many { READ_MANY } else { READ }, at)?;
            for block in into {
                card.receive(block)?;
                *done += 1;
            }
            if is_many {
                card.unfinished = Unfinished::Stop;
                // Past the last block of a card some complain here, and what was read is still right.
                card.command(STOP, 0)?;
            }
        }
        if is_many { self.until_ready() } else { Some(()) }
    }

    /// Writes the blocks from `done` to `end`, or zeros, and counts those that the card took.
    fn write_run(&mut self, at: u32, from: Option<&[Block]>, end: u32, done: &mut u32) -> Option<()> {
        let start = *done;
        let is_many = end - start > 1;
        self.unfinished = if is_many { Unfinished::WriteMany } else { Unfinished::Write };
        self.cause.command = None;
        let (mut next, mut waited) = (Next::Order, 0);
        'write: loop {
            {
                let mut card = self.select()?;
                // As long as the card keeps up, it stays selected.
                while card.is_ready()? {
                    waited = 0;
                    next = match next {
                        Next::Order => {
                            card.order(if is_many { WRITE_MANY } else { WRITE }, at)?;
                            Next::Block(start)
                        }
                        Next::Block(number) => {
                            *done = number;
                            if number < end {
                                let block = from.and_then(|from| from.get(number as usize));
                                card.send(if is_many { DATA_OF_MANY } else { DATA }, block)?;
                                Next::Block(number + 1)
                            } else if is_many {
                                card.write(&[NO_MORE, 0xff])?;
                                Next::Nothing
                            } else {
                                break 'write;
                            }
                        }
                        Next::Nothing => break 'write,
                    };
                }
            }
            self.bear_with(&mut waited)?;
        }
        self.unfinished = Unfinished::Nothing;
        // Taking a block is one thing, and having it is another. The card does not say which one it lost.
        let has_all = self.status();
        if has_all.is_none() {
            *done = start;
        }
        has_all
    }

    /// Does all that a call is about, and what goes wrong again. `run` is one command: where the card has the block after
    /// those that are done, and the number after the last one that it may do. It counts those that went well.
    ///
    /// It is told what to do, and does not choose it, so a program that only reads has nothing that writes.
    #[inline(never)]
    fn go_through(
        &mut self,
        command: u8,
        first: u32,
        count: u32,
        run: &mut dyn FnMut(&mut Self, u32, u32, &mut u32) -> Option<()>,
    ) -> Result<(), Fault> {
        let mut done = 0;
        // Nothing was wrong until now.
        (self.tries, self.fault) = (0, Fault::Stopped);
        while done < count {
            let block = first + done;
            self.ready(block)?;
            if first.checked_add(count).is_none_or(|end| end > self.count) {
                self.cause.command = Some(command);
                _ = self.no::<()>(What::Beyond, None);
                self.tell(Some(first));
                return Err(Fault::Damaged);
            }
            let at = if self.counts_blocks { block } else { block * BLOCK as u32 };
            let end = count.min(done + RUN);
            if run(self, at, end, &mut done).is_some() {
                self.unfinished = Unfinished::Nothing;
            } else {
                self.try_again(first + done)?;
            }
        }
        Ok(())
    }

    /// Whether to do that, after some trouble with a block.
    fn try_again(&mut self, block: u32) -> Result<(), Fault> {
        if self.fault == Fault::Stopped {
            return Err(Fault::Stopped);
        }
        // The wires can be the reason for anything that goes wrong at the higher speed.
        if self.pace == Pace::High {
            self.pace = Pace::Fast;
            return Ok(());
        }
        self.tries += 1;
        if !self.was(What::Refused) && self.tries < TRIES {
            return Ok(());
        }
        // What comes from a card that is on its way out says nothing about the card.
        self.slot.wait(0)?;
        self.tell(Some(block));
        Err(Fault::Damaged)
    }
}

impl<S: Slot> Blocks for Card<S> {
    const IS_SHARED: bool = S::IS_SHARED;

    fn run(work: &mut dyn FnMut()) -> impl Future<Output = ()> {
        S::run(work)
    }

    /// Starts the card, and tries again without power in between if that does not work.
    fn start(&mut self) -> Result<(), Fault> {
        self.tries = 0;
        loop {
            if self.wake_up().is_some() {
                self.told = None;
                return Ok(());
            }
            if self.fault == Fault::Stopped {
                return Err(Fault::Stopped);
            }
            self.tries += 1;
            // Nobody is there, and asking more would only make a person wait.
            let is_away = self.fault == Fault::Gone || self.was(What::Silent);
            if self.fault == Fault::Gone || is_away && self.tries > 1 || self.tries == TRIES {
                self.tell(None);
                return Err(if is_away { Fault::Gone } else { Fault::Damaged });
            }
            self.slot.power_cycle()?;
        }
    }

    fn count(&self) -> u32 {
        self.count
    }

    fn is_locked(&self) -> bool {
        self.count > 0 && self.is_locked
    }

    fn read(&mut self, first: u32, into: &mut [Block]) -> Result<(), Fault> {
        self.go_through(READ, first, into.len() as u32, &mut |card, at, end, done| {
            let run = into.get_mut(*done as usize..end as usize).unwrap_or_default();
            card.read_run(at, run, done)
        })
    }

    fn write(&mut self, first: u32, from: &[Block]) -> Result<(), Fault> {
        self.go_through(WRITE, first, from.len() as u32, &mut |card, at, end, done| {
            card.write_run(at, Some(from), end, done)
        })
    }

    fn zero(&mut self, first: u32, count: u32) -> Result<(), Fault> {
        self.go_through(WRITE, first, count, &mut |card, at, end, done| card.write_run(at, None, end, done))
    }
}

/// How many blocks a card has, from what it says about its layout (5.3). 0 is that it says nothing that we know.
fn capacity(layout: &[u8; 64]) -> u32 {
    let [kind, .., size, a, b, c, d, e] = *layout.first_chunk::<11>().unwrap_or(&[0xff; 11]);
    let [a, b, c, d, e] = [a, b, c, d, e].map(u32::from);
    match kind >> 6 {
        // In units of so many blocks: the bytes of a card of 4 GB are one too many for the number.
        0 => {
            let unit = (d << 1 & 6 | e >> 7) + 2 + u32::from(size & 0xf);
            unit.checked_sub(9).map_or(0, |unit| ((a << 10 & 0xc00 | b << 2 | c >> 6) + 1) << unit)
        }
        1 => ((b << 16 & 0x3f_0000 | c << 8 | d) + 1) << 10,
        _ => 0,
    }
}

/// Already in its place, with the bit after it still 0.
fn crc7(bytes: &[u8]) -> u8 {
    bytes
        .iter()
        .fold(0, |sum, byte| (0..8).fold(sum ^ byte, |sum, _| sum << 1 ^ if sum & 0x80 != 0 { 0x12 } else { 0 }))
}

/// The same sum for a block, without a table: a byte changes the next one in four places.
fn crc16(bytes: &[u8]) -> u16 {
    bytes.iter().fold(0, |sum, byte| {
        let byte = sum >> 8 ^ u16::from(*byte);
        let byte = byte ^ byte >> 4;
        sum << 8 ^ byte << 12 ^ byte << 5 ^ byte
    })
}
