// SPDX-License-Identifier: GPL-3.0-only

use core::{
    cell::Cell,
    future::poll_fn,
    task::{Context, Poll, ready},
};

use embassy_futures::{join::join, select::select};
use embassy_time::{Duration, Timer};
use oxiflipper_hid::{DiskIdentity, Name};
use oxiflipper_storage::Error;

use crate::{
    End, Gone, Kind, Line, RELEASE, Room,
    device::{Looks, Request, Role},
    line::PACKET,
    page::Page,
};

/// How much current it may take, in milliamperes. The other roles ask for 500.
const POWER: u16 = 100;
/// Nothing says when the computer has read that the eject worked, and a drive that goes away before that is an error to
/// it.
const FAREWELL: Duration = Duration::from_millis(500);
/// Every drive has blocks of this size here.
pub const BLOCK: usize = 512;

const FROM_COMPUTER: End = End::from_computer(1);
const TO_COMPUTER: End = End::to_computer(2);

/// A drive of the class for mass storage, with the commands of SCSI over the two endpoints of its version 1.0.
pub struct Disk<'d> {
    line: &'d Line<'d>,
    state: &'d DiskState,
}

/// What is on the drive, as whoever has the image file answers.
#[expect(async_fn_in_trait, reason = "the device has one executor, so no future has to cross to another thread")]
pub trait Blocks {
    fn count(&self) -> u32;
    fn is_read_only(&self) -> bool;
    /// Whole blocks from this one on, and never none.
    async fn read(&mut self, first: u32, into: &mut [u8]) -> Result<(), Error>;
    /// Afterwards they are safe.
    async fn write(&mut self, first: u32, bytes: &[u8]) -> Result<(), Error>;
}

pub struct DiskState {
    identity: DiskIdentity,
    number: DiskNumber,
    sense: Cell<Sense>,
}

/// What tells the computer one disk from another. USB has no room for a longer one.
pub type DiskNumber = Name<126>;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Ended {
    /// The person ejected it at the computer, which has written all of it by then.
    Ejected,
    /// It went away without that: the cable is out, or the computer went to sleep or off.
    Gone,
}

/// Why the last command failed, for the computer to ask: the kind, and the reason.
#[derive(Clone, Copy)]
struct Sense(u8, u8);

impl Sense {
    const NONE: Self = Self(0, 0);
    const READ_FAILED: Self = Self(3, 0x11);
    const WRITE_FAILED: Self = Self(3, 0x0C);
    const NO_SUCH_COMMAND: Self = Self(5, 0x20);
    const NO_SUCH_BLOCK: Self = Self(5, 0x21);
    const WRONG_FIELD: Self = Self(5, 0x24);
    const NO_SUCH_DRIVE: Self = Self(5, 0x25);
    const IS_READ_ONLY: Self = Self(7, 0x27);
}

/// One command, around which the computer wraps what it expects to move.
struct Command {
    tag: [u8; 4],
    /// How many bytes, and whether they are for the computer.
    length: u32,
    is_answer: bool,
    drive: u8,
    bytes: [u8; 16],
}

/// What a command asks for.
enum Job {
    Nothing,
    Eject,
    /// The answer, which is so long.
    Say(usize),
    Read {
        first: u32,
        count: u32,
    },
    Write {
        first: u32,
        count: u32,
    },
}

/// How a command went, in the numbers of the class, and how much of what the computer expected did not move.
struct Outcome {
    status: u8,
    rest: u32,
    /// What the computer gets before it hears that: so much of the answer.
    says: Option<usize>,
}

const WENT_WELL: u8 = 0;
const FAILED: u8 = 1;
/// The computer expects the bytes to move the other way.
const WRONG_WAY: u8 = 2;

const LONGEST_ANSWER: usize = 40;

impl DiskState {
    /// The number goes in place of the one of the identity.
    pub const fn new(identity: DiskIdentity, number: DiskNumber) -> Self {
        Self { identity, number, sense: Cell::new(Sense::NONE) }
    }

    fn inquire(&self, of: u8, page: u8, answer: &mut Page<'_>) -> Result<(), Sense> {
        /// For a page of version 2 of SCSI's primary commands, of a drive whose medium can be taken out.
        const DRIVE: [u8; 8] = [0, 0x80, 4, 2, 31, 0, 0, 0];
        match (of & 0b11, page) {
            (0, 0) => {
                answer.put(&DRIVE);
                let DiskIdentity { maker, model, revision, .. } = &self.identity;
                for (text, size) in [(maker.as_str(), 8), (model.as_str(), 16), (revision.as_str(), 4)] {
                    for letter in text.bytes().chain(core::iter::repeat(b' ')).take(size) {
                        answer.put(&[letter]);
                    }
                }
            }
            (1, 0) => answer.put(&[0, 0, 0, 3, 0, 0x80, 0x83]),
            // The number is in the descriptors of USB, so there is none here.
            (1, 0x80 | 0x83) => answer.put(&[0, page, 0, 0]),
            _ => return Err(Sense::WRONG_FIELD),
        }
        Ok(())
    }

    /// What to do for this. The numbers of the commands are those of SCSI.
    fn plan(&self, command: &Command, blocks: &impl Blocks, answer: &mut [u8; LONGEST_ANSWER]) -> Result<Job, Sense> {
        let [code, b1, b2, b3, b4, b5, b6, b7, b8, b9, b10, b11, b12, b13, ..] = command.bytes;
        let (long, longer) = ([b6, b7, b8, b9], [b10, b11, b12, b13]);
        let pair = u32::from(u16::from_be_bytes([b7, b8]));
        let protection = if blocks.is_read_only() { 0x80 } else { 0 };
        let count = blocks.count().to_be_bytes();
        let last = blocks.count().saturating_sub(1).to_be_bytes();
        let size = (BLOCK as u32).to_be_bytes();
        let mut page = Page::new(answer, 0);
        let room = match code {
            // Whether it is ready, whether it stays in, and that everything has to be on it.
            0x00 | 0x1E | 0x35 => return Ok(Job::Nothing),
            0x1B if b4 & 0xF3 == 2 => return Ok(Job::Eject),
            0x1B => return Ok(Job::Nothing),
            0x03 => {
                let Sense(kind, reason) = self.sense.get();
                page.put(&[0x70, 0, kind, 0, 0, 0, 0, 10, 0, 0, 0, 0, reason, 0, 0, 0, 0, 0]);
                b4.into()
            }
            0x12 => {
                self.inquire(b1, b2, &mut page)?;
                u16::from_be_bytes([b3, b4]).into()
            }
            0x1A => {
                page.put(&[3, 0, protection, 0]);
                b4.into()
            }
            0x5A => {
                page.put(&[0, 6, 0, protection, 0, 0, 0, 0]);
                pair
            }
            0x23 => {
                page.put(&[0, 0, 0, 8]);
                page.put(&count);
                // The medium is formatted.
                page.put(&[2, 0, 2, 0]);
                pair
            }
            0x25 => {
                page.put(&last);
                page.put(&size);
                u32::MAX
            }
            0x9E if b1 & 0x1F == 0x10 => {
                page.put(&[0; 4]);
                page.put(&last);
                page.put(&size);
                page.put(&[0; 20]);
                u32::from_be_bytes(longer)
            }
            // Which drives there are. None of them is a well-known one.
            0xA0 if b2 <= 2 && u32::from_be_bytes(long) >= 16 => {
                let list = if b2 == 1 { 0 } else { 8 };
                page.put(&[0, 0, 0, list, 0, 0, 0, 0]);
                page.put(&[0; 8][..list.into()]);
                u32::from_be_bytes(long)
            }
            0xA0 => return Err(Sense::WRONG_FIELD),
            _ => {
                let (first, count) = match code {
                    0x08 | 0x0A => {
                        let count = if b4 == 0 { 256 } else { b4.into() };
                        (u32::from_be_bytes([0, b1 & 0x1F, b2, b3]), count)
                    }
                    0x28 | 0x2A => (u32::from_be_bytes([b2, b3, b4, b5]), pair),
                    0xA8 | 0xAA => (u32::from_be_bytes([b2, b3, b4, b5]), u32::from_be_bytes(long)),
                    0x88 | 0x8A if [b2, b3, b4, b5] != [0; 4] => return Err(Sense::NO_SUCH_BLOCK),
                    0x88 | 0x8A => (u32::from_be_bytes(long), u32::from_be_bytes(longer)),
                    _ => return Err(Sense::NO_SUCH_COMMAND),
                };
                if count.checked_mul(BLOCK as u32) != Some(command.length) {
                    return Err(Sense::WRONG_FIELD);
                }
                if first.checked_add(count).is_none_or(|end| end > blocks.count()) {
                    return Err(Sense::NO_SUCH_BLOCK);
                }
                let is_for_reading = code & 0xF == 8;
                if !is_for_reading && blocks.is_read_only() {
                    return Err(Sense::IS_READ_ONLY);
                }
                return Ok(if is_for_reading { Job::Read { first, count } } else { Job::Write { first, count } });
            }
        };
        Ok(Job::Say(page.length().min(room as usize)))
    }
}

impl Command {
    fn parse(packet: &[u8]) -> Option<Self> {
        let ([b'U', b'S', b'B', b'C', rest @ ..], []) = packet.split_first_chunk::<31>()? else { return None };
        let (tag, rest) = rest.split_first_chunk()?;
        let (length, rest) = rest.split_first_chunk()?;
        let ([way, drive, count], bytes) = rest.split_first_chunk()?;
        if *drive > 15 || !(1..=16).contains(count) {
            return None;
        }
        let (length, is_answer) = (u32::from_le_bytes(*length), way & 0x80 != 0);
        Some(Self { tag: *tag, length, is_answer, drive: *drive, bytes: *bytes.first_chunk()? })
    }

    fn ends(&self, Outcome { status, rest, .. }: Outcome) -> [u8; 13] {
        let ([t0, t1, t2, t3], [r0, r1, r2, r3]) = (self.tag, rest.to_le_bytes());
        [b'U', b'S', b'B', b'S', t0, t1, t2, t3, r0, r1, r2, r3, status]
    }
}

impl<'d> Disk<'d> {
    pub const fn new(room: &'d Room<'d, DiskState>) -> Self {
        Self { line: &room.line, state: &room.role }
    }

    pub const fn line(&self) -> &'d Line<'d> {
        self.line
    }

    /// Lets the computer read and write once it is there. The buffer holds what is on its way, and has to be at least two
    /// blocks: the longer it is, the fewer times the card is asked.
    pub async fn serve(&mut self, blocks: &mut impl Blocks, buffer: &mut [u8]) -> Ended {
        self.line.here().await;
        if self.answer(blocks, buffer).await.is_err() {
            return Ended::Gone;
        }
        select(self.line.gone(), Timer::after(FAREWELL)).await;
        Ended::Ejected
    }

    /// Until the computer ejects it.
    async fn answer(&self, blocks: &mut impl Blocks, buffer: &mut [u8]) -> Result<(), Gone> {
        loop {
            let mut packet = [0; PACKET];
            let length = self.line.read(FROM_COMPUTER, &mut packet).await?;
            let Some(command) = Command::parse(&packet[..length]) else { continue };
            let answer = packet.first_chunk_mut().ok_or(Gone)?;
            let job = match command.drive {
                0 => self.state.plan(&command, blocks, answer),
                _ => Err(Sense::NO_SUCH_DRIVE),
            };
            let is_last = matches!((&job, command.length), (Ok(Job::Eject), 0));
            let outcome = self.carry_out(&command, job, blocks, buffer).await?;
            if let Some(count) = outcome.says {
                self.say(&answer[..count]).await?;
            }
            self.say(&command.ends(outcome)).await?;
            if is_last {
                return Ok(());
            }
        }
    }

    async fn carry_out(
        &self,
        command: &Command,
        job: Result<Job, Sense>,
        blocks: &mut impl Blocks,
        buffer: &mut [u8],
    ) -> Result<Outcome, Gone> {
        let Command { length, is_answer, .. } = *command;
        if !is_answer && !matches!(job, Ok(Job::Write { .. })) {
            self.pass_over(length).await?;
        }
        if job.is_ok() {
            self.state.sense.set(Sense::NONE);
        }
        let is_wrong_way = match job {
            Ok(Job::Say(_) | Job::Read { .. }) => !is_answer,
            Ok(Job::Write { .. }) => is_answer,
            _ => false,
        };
        let failed = |why, rest| {
            self.state.sense.set(why);
            // Or the computer would take how it went for the rest of the answer.
            Outcome { status: FAILED, rest, says: (is_answer && length > 0).then_some(0) }
        };
        let (first, count, is_read) = match job {
            _ if is_wrong_way && length > 0 => return Ok(Outcome { status: WRONG_WAY, rest: length, says: None }),
            Ok(Job::Nothing | Job::Eject) if length > 0 => return Ok(failed(Sense::WRONG_FIELD, length)),
            Ok(Job::Nothing | Job::Eject) => return Ok(Outcome { status: WENT_WELL, rest: 0, says: None }),
            Ok(Job::Say(count)) => {
                let count = count.min(length as usize);
                let says = (length > 0).then_some(count);
                return Ok(Outcome { status: WENT_WELL, rest: length - count as u32, says });
            }
            Ok(Job::Read { first, count }) => (first, count, true),
            Ok(Job::Write { first, count }) => (first, count, false),
            Err(why) => return Ok(failed(why, length)),
        };
        let moved = self.move_blocks(first, count, is_read, blocks, buffer).await?;
        Ok(match moved {
            Ok(()) => Outcome { status: WENT_WELL, rest: 0, says: None },
            Err((why, rest)) => failed(why, rest * BLOCK as u32),
        })
    }

    /// The card and the cable go at the same time, each with its half of the buffer. When the card fails, this is why, and
    /// how many blocks did not get there.
    async fn move_blocks(
        &self,
        first: u32,
        count: u32,
        is_read: bool,
        blocks: &mut impl Blocks,
        buffer: &mut [u8],
    ) -> Result<Result<(), (Sense, u32)>, Gone> {
        let half = buffer.len() / BLOCK / 2;
        let (mut coming, rest) = buffer.split_at_mut(half * BLOCK);
        let (mut going, _) = rest.split_at_mut(half * BLOCK);
        // So many blocks came, and the last so many of them still have to go on.
        let (mut came, mut waiting) = (0, 0);
        while came < count || waiting > 0 {
            let next = (count - came).min(half as u32);
            let (into, from) = (&mut coming[..next as usize * BLOCK], &mut going[..waiting as usize * BLOCK]);
            let (at, for_card, for_cable) = match is_read {
                true => (first + came, into, from),
                false => (first + came - waiting, from, into),
            };
            let card = async {
                match is_read {
                    _ if for_card.is_empty() => Ok(()),
                    true => blocks.read(at, for_card).await,
                    false => blocks.write(at, for_card).await,
                }
            };
            let mut moved = 0;
            let cable = poll_fn(|cx| self.poll_move(cx, is_read, for_cable, &mut moved));
            let (moved, done) = join(cable, card).await;
            moved?;
            if done.is_err() {
                if is_read {
                    return Ok(Err((Sense::READ_FAILED, count - came)));
                }
                self.pass_over((count - came - next) * BLOCK as u32).await?;
                return Ok(Err((Sense::WRITE_FAILED, count - came + waiting)));
            }
            (came, waiting) = (came + next, next);
            core::mem::swap(&mut coming, &mut going);
        }
        Ok(Ok(()))
    }

    /// All of these bytes, of which so many moved.
    fn poll_move(
        &self,
        cx: &mut Context<'_>,
        is_to_computer: bool,
        bytes: &mut [u8],
        moved: &mut usize,
    ) -> Poll<Result<(), Gone>> {
        while let Some(rest @ [_, ..]) = bytes.get_mut(*moved..) {
            *moved += if is_to_computer {
                let packet = &rest[..rest.len().min(PACKET)];
                ready!(self.line.poll_write(cx, TO_COMPUTER, packet))?;
                packet.len()
            } else {
                ready!(self.line.poll_read(cx, FROM_COMPUTER, rest))?
            };
        }
        Poll::Ready(Ok(()))
    }

    /// One packet.
    async fn say(&self, bytes: &[u8]) -> Result<(), Gone> {
        poll_fn(|cx| self.line.poll_write(cx, TO_COMPUTER, bytes)).await
    }

    /// What nobody wants has to come all the same.
    async fn pass_over(&self, mut length: u32) -> Result<(), Gone> {
        poll_fn(|cx| {
            while length > 0 {
                let count = ready!(self.line.poll_read(cx, FROM_COMPUTER, &mut []))?;
                length = if count < PACKET { 0 } else { length.saturating_sub(count as u32) };
            }
            Poll::Ready(Ok(()))
        })
        .await
    }
}

impl Role for DiskState {
    fn looks(&self) -> Looks<'_> {
        let usb = &self.identity.usb;
        Looks {
            vendor: usb.vendor,
            product: usb.product,
            release: RELEASE,
            class: [0; 3],
            texts: [usb.manufacturer.as_str(), usb.name.as_str(), self.number.as_str()],
            power: POWER,
            can_wake: false,
            is_for_windows: false,
        }
    }

    fn parts(&self, page: &mut Page<'_>) {
        page.interface([0x08, 0x06, 0x50], 2, 0);
        page.end(FROM_COMPUTER, Kind::Bulk, PACKET as u16, 0, 2);
        page.end(TO_COMPUTER, Kind::Bulk, PACKET as u16, 0, 2);
    }

    /// It starts over.
    fn told(&self, _: &Line<'_>, request: Request, _: &[u8]) -> Option<()> {
        let is_known = request.is_of_class(0) && (request.request, request.value, request.length) == (0xFF, 0, 0);
        is_known.then(|| self.sense.set(Sense::NONE))
    }

    /// The number of its last drive.
    fn asked(&self, request: Request, page: &mut Page<'_>) -> Option<()> {
        let is_known = request.is_of_class(0) && (request.request, request.value, request.length) == (0xFE, 0, 1);
        is_known.then(|| page.put(&[0]))
    }
}
