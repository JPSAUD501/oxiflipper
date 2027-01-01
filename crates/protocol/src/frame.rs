// SPDX-License-Identifier: GPL-3.0-only

//! Where a message starts and ends. Each one comes after its length, and USB and Bluetooth cut them wherever they like.

use crate::{
    oxi,
    wire::{Write, Writer, key, value, varint_length},
};

/// The most bytes of one message, without its length. The largest old ones carry a picture or a ping of 1,024 bytes, or a
/// path of 255 and 512 of a file. The largest of ours is a job that found much and went wrong all the same.
pub const LARGEST: usize = 1136;

/// What is around ours in a `PB.Main`: a `command_id` of up to six bytes, a tag of two and a length of two.
const AROUND: usize = 10;
const _: () = assert!(oxi::LARGEST_MESSAGE + AROUND <= LARGEST);

/// Longer than this is not a message that someone cut badly. It is something else, and there is no way to know where the
/// next message starts.
const NONSENSE: usize = 0x1_0000;

/// Where one message waits until it was acted on.
pub struct Inbox {
    message: [u8; LARGEST],
    /// How many bytes of it are here.
    length: usize,
    /// How many it has, as far as that came.
    whole: usize,
    /// How many bits of that came, seven in each byte, or one of the two below.
    step: u8,
}

const COMES: u8 = 32;
const BROKEN: u8 = 33;

/// What an [`Inbox`] has.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Frame<'a> {
    /// Not a whole message yet.
    Coming,
    Whole(&'a [u8]),
    /// It was longer than [`LARGEST`]. This is its start, and the rest is gone. What comes after it is fine.
    TooLong(&'a [u8]),
    /// These are not messages. Nothing that comes after can be read.
    Broken,
}

impl Inbox {
    pub const fn new() -> Self {
        Self { message: [0; LARGEST], length: 0, whole: 0, step: 0 }
    }

    /// Takes the bytes up to the end of a message, and says how many it took. The rest is of the next one, and goes in
    /// after [`Inbox::clear`].
    pub fn feed(&mut self, bytes: &[u8]) -> usize {
        let mut taken = 0;
        for byte in bytes {
            if self.step == COMES {
                if self.length == self.whole {
                    break;
                }
                if let Some(place) = self.message.get_mut(self.length) {
                    *place = *byte;
                }
                self.length += 1;
            } else if self.step < COMES {
                self.whole |= usize::from(byte & 0x7F) << self.step;
                self.step = match byte & 0x80 {
                    _ if self.whole > NONSENSE => BROKEN,
                    0 => COMES,
                    _ if self.step >= 21 => BROKEN,
                    _ => self.step + 7,
                };
            }
            taken += 1;
        }
        taken
    }

    pub fn frame(&self) -> Frame<'_> {
        if self.step == BROKEN {
            return Frame::Broken;
        }
        if self.step != COMES || self.length != self.whole {
            return Frame::Coming;
        }
        self.message.get(..self.whole).map_or(Frame::TooLong(&self.message), Frame::Whole)
    }

    /// What is here of a message that is whole.
    pub fn message(&self) -> &[u8] {
        &self.message[..self.length.min(LARGEST)]
    }

    /// Makes room for the next message.
    pub const fn clear(&mut self) {
        (self.length, self.whole, self.step) = (0, 0, 0);
    }
}

impl Default for Inbox {
    fn default() -> Self {
        Self::new()
    }
}

/// What all messages have, also one that we cannot read.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Envelope {
    pub command_id: u32,
    /// Another message with the same `command_id` belongs to this one.
    pub has_next: bool,
    /// The number of what it carries.
    pub content: Option<u32>,
}

impl Envelope {
    /// Reads as much as there is. What it carries comes last in every client that is known, so the rest is there also when
    /// that is broken or cut.
    pub fn read(mut message: &[u8]) -> Self {
        let mut envelope = Self::default();
        while let Ok((number, kind)) = key(&mut message) {
            if number > 3 {
                envelope.content = Some(number);
            }
            let Ok(value) = value(&mut message, kind) else { break };
            match number {
                1 => envelope.command_id = value.uint32().unwrap_or(0),
                3 => envelope.has_next = value.number().is_ok_and(|number| number != 0),
                _ => {}
            }
        }
        envelope
    }
}

/// There is no room for it until some of what waits was sent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Full;

/// Where messages wait to be sent.
pub struct Outbox {
    bytes: [u8; LARGEST + varint_length(LARGEST)],
    start: usize,
    end: usize,
}

impl Outbox {
    pub const fn new() -> Self {
        Self { bytes: [0; LARGEST + varint_length(LARGEST)], start: 0, end: 0 }
    }

    /// Puts a message after those that wait, or nothing of it.
    pub fn put(&mut self, message: &dyn Write) -> Result<(), Full> {
        let mut letter = self.letter();
        message.write(&mut letter.to);
        letter.send()
    }

    /// Starts a message after those that wait. Nothing of it is there before [`Letter::send`].
    pub fn letter(&mut self) -> Letter<'_> {
        self.bytes.copy_within(self.start..self.end, 0);
        (self.start, self.end) = (0, self.end - self.start);
        let mut to = Writer::new(&mut self.bytes[self.end..]);
        let mut parts = [0; MOST_PARTS];
        parts[0] = to.start();
        Letter { to, parts, count: 1, end: &mut self.end }
    }

    pub const fn has_room_for(&self, bytes: usize) -> bool {
        self.bytes.len() - (self.end - self.start) >= bytes
    }

    /// Takes the next bytes to send, as many as there is room for, and says how many.
    pub fn take(&mut self, room: &mut [u8]) -> usize {
        let taken = room.len().min(self.end - self.start);
        room[..taken].copy_from_slice(&self.bytes[self.start..][..taken]);
        self.start += taken;
        taken
    }

    pub const fn is_empty(&self) -> bool {
        self.start == self.end
    }
}

/// The message around a whole one, what it carries, whose that is and the answer in it.
const MOST_PARTS: usize = 4;

/// A message on its way into an [`Outbox`], with the messages around what is written now.
pub struct Letter<'b> {
    pub to: Writer<'b>,
    parts: [usize; MOST_PARTS],
    count: usize,
    end: &'b mut usize,
}

impl Letter<'_> {
    /// Starts the message that this one ends with.
    pub fn open(&mut self, field: u32) {
        if let Some(part) = self.parts.get_mut(self.count) {
            *part = self.to.open(field);
            self.count += 1;
        }
    }

    /// Ends all of them. Nothing of it stays when it does not fit.
    pub fn send(mut self) -> Result<(), Full> {
        for part in self.parts[..self.count].iter().rev() {
            self.to.close(*part);
        }
        *self.end += self.to.finish().ok_or(Full)?;
        Ok(())
    }
}

impl Default for Outbox {
    fn default() -> Self {
        Self::new()
    }
}
