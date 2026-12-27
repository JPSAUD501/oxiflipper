// SPDX-License-Identifier: GPL-3.0-only

//! An SD card over SPI: how it starts, and how its blocks come and go.
//!
//! It asks the card to check what it receives, and checks what it gets, so a bad contact is a retry and not a file
//! with wrong bytes. This follows the "Physical Layer Simplified Specification" of the SD Association, chapter 7.

use core::ops::Range;

use crate::blocks::{BLOCK, Block, Blocks, Fault};

/// Where the card is plugged in: the bus, which others can use too, and the power.
#[allow(async_fn_in_trait, reason = "the device has one core and one executor, so no future is ever sent")]
pub trait Slot {
    type Turn<'a>: Turn
    where
        Self: 'a;

    /// Waits for the bus, and has it until the turn is dropped.
    async fn turn(&mut self) -> Self::Turn<'_>;
    /// Gives at least 74 clocks at the slow pace, with the card not selected. A card needs them to wake up.
    async fn wake(&mut self);
    /// Takes the power from the card for as long as it needs to forget everything, where the hardware can do that.
    async fn power_cycle(&mut self);
    /// Waits, with the bus free for others. It is [`Fault::Gone`] when the slot can tell that no card is in it.
    async fn wait(&mut self, micros: u32) -> Result<(), Fault>;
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
#[allow(async_fn_in_trait, reason = "as above")]
pub trait Line {
    async fn write(&mut self, bytes: &[u8]) -> Result<(), Fault>;
    /// Reads while it sends ones, which is what a card takes for silence.
    async fn read(&mut self, into: &mut [u8]) -> Result<(), Fault>;
    /// As [`Slot::wait`], but nobody else can use the bus.
    async fn wait(&mut self, micros: u32) -> Result<(), Fault>;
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
    identity: Identity,
}

/// What the card was doing when a call was dropped or failed, and what has to be done about it before the next one.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Unfinished {
    Read,
    /// It was told to stop a long read, and can be busy with that.
    Stop,
    Write,
    WriteMany,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Trouble {
    /// Nothing that makes sense comes back.
    Silent,
    /// The bytes did not arrive as they were sent. It is worth another try.
    Garbled,
    Damaged,
    /// The slot is empty.
    Gone,
}

impl From<Fault> for Trouble {
    fn from(fault: Fault) -> Self {
        match fault {
            Fault::Gone => Self::Gone,
            Fault::Damaged => Self::Garbled,
        }
    }
}

/// An SD card. It is [`Blocks`], and nothing works until [`Blocks::start`].
pub struct Card<S> {
    slot: S,
    started: Option<Started>,
    unfinished: Option<Unfinished>,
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

/// Sends a command, and gives the first byte of the answer.
async fn command(line: &mut impl Line, index: u8, value: u32) -> Result<u8, Trouble> {
    let [a, b, c, d] = value.to_be_bytes();
    let mut frame = [0xff, 0x40 | index, a, b, c, d, 0];
    frame[6] = crc7(&frame[1..6]) | 1;
    line.write(&frame).await?;
    let mut byte = [0];
    if index == STOP {
        // This one comes in the middle of a block, and the byte after it is still of the block.
        line.read(&mut byte).await?;
    }
    for _ in 0..10 {
        line.read(&mut byte).await?;
        if byte[0] & 0x80 == 0 {
            return Ok(byte[0]);
        }
    }
    Err(Trouble::Silent)
}

/// Sends a command that has to be taken without a complaint.
async fn order(line: &mut impl Line, index: u8, value: u32) -> Result<(), Trouble> {
    match command(line, index, value).await? {
        0 => Ok(()),
        // It started over by itself, as after a bad contact with the power.
        answer if answer & IDLE != 0 => Err(Trouble::Silent),
        answer if answer & NOT_RECEIVED != 0 => Err(Trouble::Garbled),
        _ => Err(Trouble::Damaged),
    }
}

/// Reads a block that the card is about to send, or one of the shorter ones about itself.
async fn receive(line: &mut impl Line, into: &mut [u8]) -> Result<(), Trouble> {
    const STEP: u32 = 50;
    let (mut byte, mut quick, mut waited) = ([0xff], 32, 0);
    loop {
        line.read(&mut byte).await?;
        match byte[0] {
            0xff if quick > 0 => quick -= 1,
            0xff if waited < READ_LIMIT => {
                line.wait(STEP).await?;
                waited += STEP;
            }
            0xff => return Err(Trouble::Silent),
            DATA => break,
            // It says why it cannot, and all of the reasons are about this block.
            reason if reason & 0xf0 == 0 => return Err(Trouble::Damaged),
            _ => return Err(Trouble::Garbled),
        }
    }
    line.read(into).await?;
    let mut sum = [0; 2];
    line.read(&mut sum).await?;
    if u16::from_be_bytes(sum) == crc16(into) { Ok(()) } else { Err(Trouble::Garbled) }
}

/// Sends a block, or one of zeros, and gives whether the card took it.
async fn send(line: &mut impl Line, mark: u8, block: Option<&Block>) -> Result<(), Trouble> {
    line.write(&[0xff, mark]).await?;
    let sum = match block {
        Some(block) => {
            line.write(block).await?;
            crc16(block)
        }
        None => {
            for _ in 0..BLOCK / ZEROS.len() {
                line.write(&ZEROS).await?;
            }
            0
        }
    };
    line.write(&sum.to_be_bytes()).await?;
    let mut byte = [0xff];
    for _ in 0..8 {
        line.read(&mut byte).await?;
        match byte[0] & 0x1f {
            0x1f => {}
            0x05 => return Ok(()),
            0x0d => return Err(Trouble::Damaged),
            _ => return Err(Trouble::Garbled),
        }
    }
    Err(Trouble::Silent)
}

/// Whether the card is done with what it got. It says that it is busy with zeros.
async fn is_ready(line: &mut impl Line) -> Result<bool, Trouble> {
    for _ in 0..4 {
        let mut bytes = [0; 8];
        line.read(&mut bytes).await?;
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

/// The waits for a card that is busy, each longer than the one before.
struct Patience {
    waited: u32,
    step: u32,
}

impl Patience {
    const NEW: Self = Self { waited: 0, step: 20 };

    async fn wait(&mut self, slot: &mut impl Slot) -> Result<(), Trouble> {
        if self.waited >= BUSY_LIMIT {
            return Err(Trouble::Silent);
        }
        slot.wait(self.step).await?;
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
        Self { slot, started: None, unfinished: None }
    }

    /// `None` until it started, and again once it is gone.
    pub fn identity(&self) -> Option<Identity> {
        self.started.map(|started| started.identity)
    }

    async fn wake_up(&mut self) -> Result<Started, Trouble> {
        self.slot.wait(1000).await?;
        self.slot.wake().await;
        if !self.go_idle(2).await {
            // It may still be in the middle of what it did before the device started over.
            self.clear(Pace::Slow, Unfinished::WriteMany).await?;
            if !self.go_idle(8).await {
                return Err(Trouble::Silent);
            }
        }
        let is_new = {
            let turn = &mut self.slot.turn().await;
            let line = &mut turn.select(Pace::Slow);
            command(line, CHECKS, 1).await?;
            // 3.3 V, and a pattern that has to come back. The first cards do not know the question.
            if command(line, VOLTAGE, 0x1aa).await? & ILLEGAL != 0 {
                false
            } else {
                let mut answer = [0; 4];
                line.read(&mut answer).await?;
                if answer[2] & 0xf != 1 || answer[3] != 0xaa {
                    return Err(Trouble::Garbled);
                }
                true
            }
        };
        let (mut waited, mut step) = (0, 1000);
        // Whoever knows the question before also hears that we can count in blocks.
        let mut offer = if is_new { 0x4000_0000 } else { 0 };
        loop {
            let answer = {
                let turn = &mut self.slot.turn().await;
                let line = &mut turn.select(Pace::Slow);
                command(line, SPECIAL, 0).await?;
                command(line, START_UP, offer).await?
            };
            match answer {
                0 => break,
                // Upstream asks again without that, for cards which refuse to hear it.
                _ if answer & ILLEGAL != 0 && offer != 0 => offer = 0,
                _ if answer & ILLEGAL != 0 => return Err(Trouble::Damaged),
                _ if waited >= START_LIMIT => return Err(Trouble::Silent),
                _ => {}
            }
            self.slot.wait(step).await?;
            waited += step;
            step = (step * 2).min(20_000);
        }
        let mut conditions = [0; 4];
        if is_new {
            let turn = &mut self.slot.turn().await;
            let line = &mut turn.select(Pace::Slow);
            order(line, CONDITIONS, 0).await?;
            line.read(&mut conditions).await?;
        }
        let counts_blocks = conditions[0] & 0x40 != 0;
        if !counts_blocks {
            order(&mut self.slot.turn().await.select(Pace::Slow), BLOCK_LENGTH, BLOCK as u32).await?;
        }
        let (mut layout, mut identity) = ([0; 16], [0; 16]);
        for (index, into) in [(LAYOUT, &mut layout), (IDENTITY, &mut identity)] {
            self.ask(index, 0, into).await?;
        }
        let count = capacity(&layout).ok_or(Trouble::Damaged)?;
        let pace = if bits(&layout, SWITCHES, 1) == 1 { self.speed_up().await } else { Pace::Fast };
        Ok(Started { counts_blocks, count, pace, identity: Identity(identity) })
    }

    /// Asks the card something about itself.
    async fn ask(&mut self, index: u8, value: u32, into: &mut [u8]) -> Result<(), Trouble> {
        let turn = &mut self.slot.turn().await;
        let line = &mut turn.select(Pace::Fast);
        order(line, index, value).await?;
        receive(line, into).await
    }

    /// Asks for the faster of the two speeds, and leaves everything else as it is (4.3.10). A card that says nothing
    /// about it goes on at the speed that every card has.
    async fn speed_up(&mut self) -> Pace {
        let mut answer = [0; 64];
        match self.ask(SWITCH, 0x80ff_fff1, &mut answer).await {
            // It counts from eight clocks after the answer, which are over when the card is let go.
            Ok(()) if answer[16] & 0xf == 1 => Pace::High,
            Ok(()) => Pace::Fast,
            Err(_) => {
                self.unfinished = Some(Unfinished::Read);
                Pace::Fast
            }
        }
    }

    async fn go_idle(&mut self, tries: u32) -> bool {
        for _ in 0..tries {
            if command(&mut self.slot.turn().await.select(Pace::Slow), GO_IDLE, 0).await == Ok(IDLE) {
                return true;
            }
            if self.slot.wait(1000).await.is_err() {
                break;
            }
        }
        false
    }

    /// Starts the card, and tries again without power in between if that does not work.
    async fn begin(&mut self) -> Result<Started, Fault> {
        let mut last = Trouble::Silent;
        for turn in 0..TRIES {
            if turn > 0 {
                self.slot.power_cycle().await;
            }
            match self.wake_up().await {
                Ok(started) => return Ok(started),
                Err(Trouble::Gone) => return Err(Fault::Gone),
                // Nobody is there, and asking more would only make a person wait.
                Err(Trouble::Silent) if turn > 0 => return Err(Fault::Gone),
                Err(trouble) => last = trouble,
            }
        }
        Err(if last == Trouble::Silent { Fault::Gone } else { Fault::Damaged })
    }

    /// Waits until the card is done with what it got. Others can use the bus meanwhile. It is for a card that is in the
    /// middle of nothing, because it is let go at the end.
    async fn until_ready(&mut self, pace: Pace) -> Result<(), Trouble> {
        let mut patience = Patience::NEW;
        while !is_ready(&mut self.slot.turn().await.select(pace)).await? {
            patience.wait(&mut self.slot).await?;
        }
        Ok(())
    }

    /// Leads the card out of whatever it is in the middle of.
    async fn clear(&mut self, pace: Pace, unfinished: Unfinished) -> Result<(), Trouble> {
        // In the middle of a read it is not busy, and zeros are what it reads.
        if unfinished != Unfinished::Read {
            self.until_ready(pace).await?;
        }
        {
            let turn = &mut self.slot.turn().await;
            let line = &mut turn.select(pace);
            // The rest of the block that was on its way. The card counts it, sees that the sum is wrong, and drops it.
            for _ in 0..9 {
                line.write(&ONES).await?;
            }
            if matches!(unfinished, Unfinished::Write | Unfinished::WriteMany) {
                // Or it was still waiting for the block. Then it gets one, also with a wrong sum.
                line.write(&[if unfinished == Unfinished::Write { DATA } else { DATA_OF_MANY }]).await?;
                for _ in 0..8 {
                    line.write(&ONES).await?;
                }
                line.write(&[0, 0, 0xff, 0xff]).await?;
            }
            if unfinished != Unfinished::Write {
                // After a block with a wrong sum, a long write ends with this too, and not with the mark that it has
                // for its end (7.3.3.1). When there is nothing to stop, the card says so, and that is fine.
                _ = command(line, STOP, 0).await;
            }
        }
        self.until_ready(pace).await
    }

    async fn status(&mut self, pace: Pace) -> Result<(), Trouble> {
        let turn = &mut self.slot.turn().await;
        let line = &mut turn.select(pace);
        let first = order(line, STATUS, 0).await;
        let mut second = [0];
        line.read(&mut second).await?;
        first?;
        if second[0] == 0 { Ok(()) } else { Err(Trouble::Damaged) }
    }

    /// Gets the card ready for the next command.
    async fn ready(&mut self) -> Result<Started, Fault> {
        let started = self.started.ok_or(Fault::Gone)?;
        let Some(unfinished) = self.unfinished else { return Ok(started) };
        let mut waited = 0;
        loop {
            let cleared = self.clear(started.pace, unfinished).await.is_ok();
            // The first answer can be about what was cut short.
            if cleared && (self.status(started.pace).await.is_ok() || self.status(started.pace).await.is_ok()) {
                self.unfinished = None;
                return Ok(started);
            }
            // A card can still be looking for the block that nobody wants anymore, and it may hear nothing until it
            // sent that.
            const STEP: u32 = 10_000;
            if unfinished != Unfinished::Read || waited >= READ_LIMIT || self.slot.wait(STEP).await.is_err() {
                break;
            }
            waited += STEP;
        }
        self.unfinished = None;
        // Only a card that lost its power has to start again. It may be another one, or have been in another device,
        // so what we know of its files no longer counts, and starting it is for who mounts it.
        self.started = None;
        Err(Fault::Gone)
    }

    /// Reads as many blocks as go well, and counts them.
    async fn read_run(
        &mut self,
        (pace, at): (Pace, u32),
        into: impl ExactSizeIterator<Item = &mut Block>,
        done: &mut u32,
    ) -> Result<(), Trouble> {
        let is_many = into.len() > 1;
        self.unfinished = Some(Unfinished::Read);
        {
            let turn = &mut self.slot.turn().await;
            let line = &mut turn.select(pace);
            order(line, if is_many { READ_MANY } else { READ }, at).await?;
            for block in into {
                receive(line, block).await?;
                *done += 1;
            }
            if is_many {
                self.unfinished = Some(Unfinished::Stop);
                // Past the last block of a card some complain here, and what was read is still right.
                command(line, STOP, 0).await?;
            }
        }
        if is_many {
            self.until_ready(pace).await?;
        }
        self.unfinished = None;
        Ok(())
    }

    async fn write_run(
        &mut self,
        (pace, at): (Pace, u32),
        from: Source<'_>,
        range: Range<u32>,
        done: &mut u32,
    ) -> Result<(), Trouble> {
        let is_many = range.len() > 1;
        self.unfinished = Some(if is_many { Unfinished::WriteMany } else { Unfinished::Write });
        let (mut next, mut patience) = (Next::Order, Patience::NEW);
        'write: loop {
            {
                let turn = &mut self.slot.turn().await;
                let line = &mut turn.select(pace);
                // As long as the card keeps up, it stays selected.
                while is_ready(line).await? {
                    patience = Patience::NEW;
                    if let Next::Block(number) = next {
                        *done = number;
                    }
                    next = match next {
                        Next::Order => {
                            order(line, if is_many { WRITE_MANY } else { WRITE }, at).await?;
                            Next::Block(range.start)
                        }
                        Next::Block(number) if number < range.end => {
                            send(line, if is_many { DATA_OF_MANY } else { DATA }, from.get(number)).await?;
                            Next::Block(number + 1)
                        }
                        Next::Block(_) if is_many => {
                            line.write(&[NO_MORE, 0xff]).await?;
                            Next::Nothing
                        }
                        Next::Block(_) | Next::Nothing => break 'write,
                    };
                }
            }
            patience.wait(&mut self.slot).await?;
        }
        self.unfinished = None;
        // Taking a block is one thing, and having it is another. The card does not say which one it lost.
        self.status(pace).await.inspect_err(|_| *done = range.start)
    }

    fn address(started: &Started, block: u32) -> u32 {
        if started.counts_blocks { block } else { block * BLOCK as u32 }
    }

    async fn write_all(&mut self, first: u32, from: Source<'_>) -> Result<(), Fault> {
        let (mut done, mut tries) = (0, 0);
        while done < from.len() {
            let started = self.ready().await?;
            check(&started, first, from.len())?;
            let (at, range) = (Self::address(&started, first + done), done..from.len().min(done + RUN));
            if let Err(trouble) = self.write_run((started.pace, at), from, range, &mut done).await {
                self.bear(trouble, &mut tries)?;
            }
        }
        Ok(())
    }

    /// Whether to try again after some trouble.
    fn bear(&mut self, trouble: Trouble, tries: &mut u32) -> Result<(), Fault> {
        // The wires can be the reason for anything that goes wrong at the higher speed.
        if let Some(started) = &mut self.started
            && started.pace == Pace::High
        {
            started.pace = Pace::Fast;
            return Ok(());
        }
        *tries += 1;
        if trouble == Trouble::Damaged || *tries == TRIES { Err(Fault::Damaged) } else { Ok(()) }
    }
}

fn check(started: &Started, first: u32, count: u32) -> Result<(), Fault> {
    let fits = first.checked_add(count).is_some_and(|end| end <= started.count);
    if fits { Ok(()) } else { Err(Fault::Damaged) }
}

impl<S: Slot> Blocks for Card<S> {
    async fn start(&mut self) -> Result<(), Fault> {
        (self.started, self.unfinished) = (None, None);
        self.started = Some(self.begin().await?);
        Ok(())
    }

    fn count(&self) -> u32 {
        self.started.map_or(0, |started| started.count)
    }

    async fn read(&mut self, first: u32, into: &mut [Block]) -> Result<(), Fault> {
        let (mut done, mut tries) = (0, 0);
        while (done as usize) < into.len() {
            let started = self.ready().await?;
            check(&started, first, into.len() as u32)?;
            let at = Self::address(&started, first + done);
            let rest = into[done as usize..].iter_mut().take(RUN as usize);
            if let Err(trouble) = self.read_run((started.pace, at), rest, &mut done).await {
                self.bear(trouble, &mut tries)?;
            }
        }
        Ok(())
    }

    async fn write(&mut self, first: u32, from: &[Block]) -> Result<(), Fault> {
        self.write_all(first, Source::These(from)).await
    }

    async fn zero(&mut self, first: u32, count: u32) -> Result<(), Fault> {
        self.write_all(first, Source::Zeros(count)).await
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
        0 => (bits(62, 12) + 1).checked_shl(bits(47, 3) + 2 + bits(80, 4))?.checked_shr(9),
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
