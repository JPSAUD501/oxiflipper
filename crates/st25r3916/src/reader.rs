// SPDX-License-Identifier: GPL-3.0-only

use embedded_hal::spi::SpiDevice;
use oxiflipper_nfc::{Cycles, Frame, Heard, Reader, Receive, Send, Step, Technology};

use crate::registers::{Command, Interrupts, Register, fifo, operation, timers, type_a};
use crate::settings::Settings;
use crate::{Event, Fault, Job, Line, Moment, Radio, v};

/// Longer than any frame takes, in either direction. 256 bytes of ISO15693 take 80 ms.
const LONGEST: Cycles = Cycles::millis(100);

/// The questions that wake a card of type A. They have seven bits, and commands of their own.
const WAKE_NEW: u8 = 0x26;
const WAKE_ALL: u8 = 0x52;

/// The field, for one reader after the other. It is off until one has something to say, and off again when this goes.
/// Between two readers it stays on, and it is theirs to ask for a [`Step::Reset`].
pub struct Reading<'a, S: SpiDevice, L: Line> {
    job: Job<'a, S, L>,
    /// What the chip is set for. Nothing is while the field is off.
    technology: Option<Technology>,
    /// Since when the air is quiet. Nothing is while somebody talks.
    quiet: Option<Moment>,
}

enum Outcome {
    /// It is in the radio.
    Frame,
    Collision(usize),
    Broken,
    Silence,
}

impl<S: SpiDevice, L: Line> Radio<S, L> {
    pub const fn reading(&mut self) -> Reading<'_, S, L> {
        Reading { job: Job(self), technology: None, quiet: None }
    }
}

impl<S: SpiDevice, L: Line> Reading<'_, S, L> {
    /// Does what the reader says until it is done. It can be dropped at any moment, and another reader can go on.
    pub async fn talk(&mut self, reader: &mut dyn Reader) -> Result<(), Fault> {
        self.job.prepare().await?;
        loop {
            let send = match reader.next() {
                Step::Send(send) => send,
                Step::Reset(off) => {
                    self.turn_off(off).await?;
                    continue;
                }
                Step::Wait(time) => {
                    // The field is the same for all of them.
                    self.settle(self.technology.unwrap_or(Technology::A)).await?;
                    let line = &mut self.job.0.line;
                    let until = line.now().plus(time);
                    line.wait(until).await;
                    continue;
                }
                Step::Over => return Ok(()),
            };
            self.settle(send.technology).await?;
            let outcome = self.exchange(&send).await?;
            let frame = &self.job.0.frame;
            reader.heard(match outcome {
                Outcome::Frame => Heard::Frame(frame),
                Outcome::Collision(at) => Heard::Collision { frame, at },
                Outcome::Broken => Heard::Broken,
                Outcome::Silence => Heard::Silence,
            });
        }
    }

    /// Turns the field on for this technology, and says nothing in it.
    pub async fn on(&mut self, technology: Technology) -> Result<(), Fault> {
        self.job.prepare().await?;
        self.settle(technology).await
    }

    async fn turn_off(&mut self, off: Cycles) -> Result<(), Fault> {
        let radio = &mut *self.job.0;
        self.technology = None;
        radio.bus.rest()?;
        let until = radio.line.now().plus(off);
        radio.line.wait(until).await;
        Ok(())
    }

    /// Sets the chip for a technology. The field goes on when it is not, and stays on when it is.
    async fn settle(&mut self, technology: Technology) -> Result<(), Fault> {
        if self.technology == Some(technology) {
            return Ok(());
        }
        let radio = &mut *self.job.0;
        if self.technology.is_none() {
            radio.turn_on(operation::DETECTOR).await?;
        } else {
            radio.bus.command(Command::Stop)?;
        }
        Settings::reader(technology).apply(&mut radio.bus)?;
        if self.technology.is_none() {
            const TALKS: u8 = operation::ON | operation::RECEIVER | operation::FIELD | operation::DETECTOR;
            radio.bus.write(Register::Operation, &[TALKS])?;
            self.quiet = Some(radio.line.now());
        }
        self.technology = Some(technology);
        Ok(())
    }

    async fn exchange(&mut self, send: &Send<'_>) -> Result<Outcome, Fault> {
        let radio = &mut *self.job.0;
        radio.bus.command(Command::Stop)?;
        radio.bus.command(Command::ResetGain)?;
        // Without a moment, somebody was dropped while the air was not quiet, and it is quiet from here on. One that is
        // minutes ago would look as if it was still to come.
        let now = radio.line.now();
        let quiet = self.quiet.take().unwrap_or(now);
        let ready = if now.since(quiet) >= send.gap { now } else { quiet.plus(send.gap) };

        let question = Question::new(send);
        radio.bus.write(Register::TypeA, &[question.type_a(send.listen.receive)])?;
        let (wait, step) = steps(send.listen.within);
        let [high, low] = wait.to_be_bytes();
        // The receiver listens again 512 cycles after the frame, when the field has settled, and before any card answers.
        const SETTLED: u8 = 8;
        radio.bus.write(Register::MaskReceiveTimer, &[SETTLED, high, low, step])?;
        let mut loaded = question.load(radio, 0, fifo::LENGTH)?;
        radio.bus.listen_for(question.interrupts())?;

        radio.line.wait(ready).await;
        radio.bus.command(question.command)?;

        // It can be so late that the answer is there together with the end of the question.
        let until = radio.line.now().plus(LONGEST);
        let (mut happened, mut at) = loop {
            let Some(Event { happened, at, .. }) = radio.next(until).await? else { return Err(Fault::Stuck) };
            if happened.has(Interrupts::SENT) {
                break (happened, radio.line.moment(at));
            }
            if happened.has(Interrupts::WATER_LEVEL) {
                loaded += question.load(radio, loaded, fifo::LENGTH - fifo::LOW)?;
            }
        };
        self.quiet = Some(at);
        if loaded < question.length {
            // The chip ran out of bytes, and no card can make anything of what it said.
            return Ok(Outcome::Broken);
        }

        radio.frame.clear();
        let mut answer = v::Answer::default();
        let mut all = happened;
        // The chip itself says when nothing came. This is only for when it does not.
        let mut until = at.plus(send.listen.within).plus(LONGEST);
        let mut has_started = false;
        while !all.has(Interrupts::RECEIVED) {
            if all.has(Interrupts::RECEIVING) {
                if !has_started {
                    has_started = true;
                    self.quiet = None;
                    until = at.plus(LONGEST);
                }
            } else if all.has(Interrupts::NO_RESPONSE) {
                return Ok(Outcome::Silence);
            }
            if question.is_v() && happened.has(Interrupts::WATER_LEVEL) && !radio.drain(&mut answer)? {
                return Ok(Outcome::Broken);
            }
            match radio.next(until).await? {
                Some(next) => (happened, at) = (next.happened, radio.line.moment(next.at)),
                // ST's library knows of frames so damaged that the chip never says that they are over. Momentum waits
                // for them until somebody leaves the app.
                None if has_started => return Ok(Outcome::Broken),
                None => return Err(Fault::Stuck),
            }
            all = all.or(happened);
        }
        self.quiet = Some(at);

        if question.is_v() {
            let is_whole = radio.drain(&mut answer)? && answer.finish(&mut radio.frame) && !radio.frame.is_cut();
            return Ok(if is_whole { Outcome::Frame } else { Outcome::Broken });
        }
        radio.receive(all, &question, send.listen.receive)
    }
}

impl<S: SpiDevice, L: Line> Radio<S, L> {
    /// Takes the answer out of the FIFO, where it is whole.
    fn receive(&mut self, happened: Interrupts, question: &Question<'_>, receive: Receive) -> Result<Outcome, Fault> {
        let waiting = self.bus.waiting()?;
        let checks_parity = receive != Receive::Kept;
        if waiting.is_broken()
            || happened.has(Interrupts::FRAMING)
            || happened.has(Interrupts::PARITY) && checks_parity && !happened.has(Interrupts::COLLISION)
        {
            return Ok(Outcome::Broken);
        }
        let Some(room) = self.room.get_mut(..waiting.bytes()) else { return Ok(Outcome::Broken) };
        self.bus.read_fifo(room)?;
        if !checks_parity {
            self.frame = Frame::from_stream(room, waiting.bits());
            return Ok(if self.frame.bits() == 0 { Outcome::Broken } else { Outcome::Frame });
        }
        // After a question that ends in the middle of a byte, the answer starts there.
        let first = question.bits % 8;
        let bits = waiting.bits().saturating_sub(first);
        let collision = match happened.has(Interrupts::COLLISION) {
            true if receive == Receive::Collisions => {
                let [place] = self.bus.read(Register::Collision)?;
                let at = usize::from(place >> 1).checked_sub(question.bits);
                let Some(at) = at.filter(|at| place & 1 == 0 && *at < bits) else { return Ok(Outcome::Broken) };
                Some(at)
            }
            true => return Ok(Outcome::Broken),
            false => None,
        };
        // Nothing is certain from the bit on that the cards did not agree about.
        let bits = collision.unwrap_or(bits);
        self.frame.receive(bits, |bytes| {
            for (at, byte) in bytes.iter_mut().enumerate() {
                let next = room.get(at + 1).copied().unwrap_or_default();
                *byte = (u16::from_le_bytes([room[at], next]) >> first) as u8;
            }
        });
        Ok(match collision {
            Some(at) => Outcome::Collision(at),
            None if bits == 0 || self.frame.is_cut() => Outcome::Broken,
            None => Outcome::Frame,
        })
    }

    /// Takes what is there of an answer of ISO15693, which can be longer than the FIFO. It says whether nothing is
    /// missing.
    fn drain(&mut self, answer: &mut v::Answer) -> Result<bool, Fault> {
        let waiting = self.bus.waiting()?;
        let mut left = waiting.bytes();
        while left > 0 {
            let room = &mut self.room[..left.min(LONGEST_READ)];
            left -= room.len();
            self.bus.read_fifo(room)?;
            room.iter().for_each(|byte| answer.push(*byte, &mut self.frame));
        }
        Ok(!waiting.is_broken())
    }
}

const LONGEST_READ: usize = oxiflipper_nfc::frame::LONGEST_STREAM;

/// What goes to the FIFO for a frame, and how the chip is told to send it.
struct Question<'a> {
    frame: &'a Frame,
    content: Content,
    command: Command,
    /// How many bytes go into the FIFO.
    length: usize,
    /// How many bits go out of it.
    bits: usize,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Content {
    /// The command says it all.
    Nothing,
    Bytes,
    Stream,
    Pauses,
}

impl<'a> Question<'a> {
    fn new(send: &Send<'a>) -> Self {
        let frame = send.frame;
        let (content, command, bits) = match (send.technology, frame.bytes(), frame.bits()) {
            (Technology::V, ..) => (Content::Pauses, Command::Transmit, v::question_length(frame) * 8),
            (Technology::A, [WAKE_NEW], 7) => (Content::Nothing, Command::TransmitReqa, 0),
            (Technology::A, [WAKE_ALL], 7) => (Content::Nothing, Command::TransmitWupa, 0),
            (Technology::A, _, bits) if frame.has_own_parity() => (Content::Stream, Command::Transmit, bits + bits / 8),
            (.., bits) => (Content::Bytes, Command::Transmit, bits),
        };
        Self { frame, content, command, length: bits.div_ceil(8), bits }
    }

    fn is_v(&self) -> bool {
        self.content == Content::Pauses
    }

    fn type_a(&self, receive: Receive) -> u8 {
        let sends = if self.content == Content::Stream { type_a::SENDS_PARITY } else { 0 };
        let hears = match receive {
            Receive::Kept => type_a::KEEPS_PARITY,
            Receive::Collisions if self.content != Content::Nothing => type_a::COLLISIONS,
            // The answer to a question that wakes cards is a standard frame, for which the data sheet wants a zero. The
            // chip says that there was a collision all the same: ST's library waits for that here, and has the zero too.
            Receive::Checked | Receive::Collisions => 0,
        };
        sends | hears
    }

    fn interrupts(&self) -> Interrupts {
        let all = Interrupts::SENT.or(Interrupts::RECEIVING).or(Interrupts::RECEIVED).or(Interrupts::NO_RESPONSE);
        if self.is_v() { all.or(Interrupts::WATER_LEVEL) } else { all }
    }

    /// Puts what comes next into the FIFO, as long as it fits, and says how much that was.
    fn load<S: SpiDevice, L: Line>(&self, radio: &mut Radio<S, L>, from: usize, fits: usize) -> Result<usize, Fault> {
        if from == 0 {
            radio.bus.set_length(self.bits)?;
        }
        let count = (self.length - from).min(fits);
        match self.content {
            Content::Nothing => {}
            Content::Bytes => radio.bus.load_fifo(self.frame.bytes())?,
            Content::Stream => {
                self.frame.to_stream(&mut radio.room);
                radio.bus.load_fifo(&radio.room[..count])?;
            }
            Content::Pauses => {
                let mut at = from;
                while at < from + count {
                    let room = &mut radio.room[..(from + count - at).min(LONGEST_READ)];
                    room.iter_mut().zip(at..).for_each(|(byte, at)| *byte = v::question(self.frame, at));
                    at += room.len();
                    radio.bus.load_fifo(room)?;
                }
            }
        }
        Ok(count)
    }
}

/// How the chip counts the time in which an answer has to start: how many steps, and which ones. It is never less than
/// what was asked for, up to the 20 seconds that it can count.
fn steps(within: Cycles) -> (u16, u8) {
    match u16::try_from(within.0.div_ceil(64).max(1)) {
        Ok(steps) => (steps, 0),
        Err(_) => (within.0.div_ceil(4096).try_into().unwrap_or(u16::MAX), timers::LONG_WAIT),
    }
}
