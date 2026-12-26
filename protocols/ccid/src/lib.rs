// SPDX-License-Identifier: GPL-3.0-only

//! What a smart card reader and a computer say to each other over USB: the Chip Card Interface Device class, of which
//! [`Slot`] is the side of the reader, with room for one card.
//!
//! Packets go in, and what to do comes out. It knows no hardware, and the card is somebody else's:
//!
//! ```text
//! slot.hear(packet)        ->  Does::Reply    ->  send slot.reply()
//!                          ->  Does::Command  ->  slot.take(into), the card thinks, slot.answer(..), send slot.reply()
//! abort, on the control pipe ->  slot.abort(value)  ->  the same as for a packet
//! ```
//!
//! What it says of itself is in [`DESCRIPTOR`]. Commands go through whole, so what the reader and the card would say to
//! each other for them, T=0 or T=1, changes nothing. All of this is from version 1.1 of the specification of the class.

#![no_std]
#![forbid(unsafe_code)]

/// The maker and the product of a reader that computers know. Linux only takes those of the list that comes with its
/// driver, and Momentum's test shows itself as this one.
pub const IDENTITY: (u16, u16) = (0x076B, 0x3A21);

/// The class of the interface. Its subclass and its protocol are zero.
pub const CLASS: u8 = 0x0B;
/// The kind of [`DESCRIPTOR`].
pub const DESCRIPTOR_KIND: u8 = 0x21;

/// The largest packet of both bulk endpoints at full speed. A shorter one ends a message.
pub const PACKET: usize = 64;
/// The longest command of the short kind: four bytes, 255 bytes with their length, and how many it asks for.
pub const COMMAND: usize = 261;
/// The longest answer to one: 256 bytes, and how it went.
pub const ANSWER: usize = 258;

const HEADER: usize = 10;

/// In kHz. There is no card that runs at it: it is what the computer works out how long to wait from.
const CLOCK: u32 = 16_000;
/// In bits each second, for the same.
const DATA_RATE: u32 = 307_200;

/// What comes after its length and its kind.
pub const DESCRIPTOR: [u8; 52] = {
    let mut all = [0; 52];
    // Version 1.1, one slot, and 5 V.
    all = put(all, 0, &[0x10, 0x01, 0, 0x01]);
    // T=0 and T=1.
    all = put(all, 4, &0b11_u32.to_le_bytes());
    all = put(all, 8, &CLOCK.to_le_bytes());
    all = put(all, 12, &CLOCK.to_le_bytes());
    // No other clock than that one, at 16, and no other rate, at 25.
    all = put(all, 17, &DATA_RATE.to_le_bytes());
    all = put(all, 21, &DATA_RATE.to_le_bytes());
    // The longest block of T=1. There is nothing to synchronize at 30, and nothing that moves at 34.
    all = put(all, 26, &254_u32.to_le_bytes());
    // Whole short commands. It sets the parameters, turns the card on and chooses the voltage by itself.
    all = put(all, 38, &0x0002_000E_u32.to_le_bytes());
    all = put(all, 42, &((HEADER + COMMAND) as u32).to_le_bytes());
    // The classes of what it sends by itself are those of the command. No display and no keys, and one slot at a time.
    put(all, 46, &[0xFF, 0xFF, 0, 0, 0, 1])
};

const fn put(mut all: [u8; 52], at: usize, bytes: &[u8]) -> [u8; 52] {
    let mut next = 0;
    while next < bytes.len() {
        all[at + next] = bytes[next];
        next += 1;
    }
    all
}

/// The request on the control pipe for [`Slot::abort`]. It has no data.
pub const ABORT: u8 = 0x01;

/// What a request on the control pipe for data gets, and nothing is for one to refuse.
pub const fn asked(request: u8) -> Option<[u8; 4]> {
    match request {
        0x02 => Some(CLOCK.to_le_bytes()),
        0x03 => Some(DATA_RATE.to_le_bytes()),
        _ => None,
    }
}

/// What there is to do now.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Does {
    Nothing,
    /// To send [`Slot::reply`], which stays until the next one.
    Reply,
    /// To give the card its command.
    Command,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Card {
    Absent,
    Off(&'static [u8]),
    On(&'static [u8]),
}

/// What the card has to do with the last command.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Work {
    None,
    /// Nobody took it yet.
    Waits(Tag),
    Thinks(Tag),
}

/// What the answer to a message repeats of it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Tag {
    slot: u8,
    number: u8,
}

/// An abort is asked for in two ways at once, and is done when both came.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Abort {
    None,
    /// The control pipe asked for the one with this number.
    OnControl(u8),
    /// A message did.
    InMessage(Tag),
}

/// The settings of a card, as the computer reads and writes them.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Parameters {
    T0([u8; 5]),
    T1([u8; 7]),
}

impl Parameters {
    /// What a card has that says nothing else.
    const FIRST: Self = Self::T0([0x11, 0x00, 0x00, 0x0A, 0x00]);

    fn read(protocol: u8, bytes: &[u8]) -> Result<Self, Error> {
        match protocol {
            0 => bytes.try_into().map(Self::T0).map_err(|_| Error::LENGTH),
            1 => bytes.try_into().map(Self::T1).map_err(|_| Error::LENGTH),
            _ => Err(Error::PROTOCOL),
        }
    }

    const fn protocol(self) -> u8 {
        match self {
            Self::T0(_) => 0,
            Self::T1(_) => 1,
        }
    }

    const fn bytes(&self) -> &[u8] {
        match self {
            Self::T0(bytes) => bytes,
            Self::T1(bytes) => bytes,
        }
    }
}

/// Why a message failed. A small number is the place of the field that is wrong.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Error(u8);

impl Error {
    const UNKNOWN: Self = Self(0);
    const LENGTH: Self = Self(1);
    const SLOT: Self = Self(5);
    const PROTOCOL: Self = Self(7);
    const VOLTAGE: Self = Self(7);
    const BUSY: Self = Self(0xE0);
    const HARDWARE: Self = Self(0xFB);
    const MUTE: Self = Self(0xFE);
    const ABORTED: Self = Self(0xFF);
}

/// The kinds of answer.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
enum Kind {
    Data = 0x80,
    Status = 0x81,
    Parameters = 0x82,
    Escape = 0x83,
    Rate = 0x84,
}

impl Kind {
    /// What a message is answered with, also when it fails.
    const fn of(message: u8) -> Self {
        match message {
            0x62 | 0x69 | 0x6F => Self::Data,
            0x61 | 0x6C | 0x6D => Self::Parameters,
            0x6B => Self::Escape,
            0x73 => Self::Rate,
            _ => Self::Status,
        }
    }
}

/// A reader with one slot.
pub struct Slot {
    card: Card,
    parameters: Parameters,
    work: Work,
    abort: Abort,
    header: [u8; HEADER],
    /// How much of the message that is coming is here, with its header.
    heard: usize,
    /// What the last message carried, or the start of it.
    data: [u8; COMMAND],
    /// How long all of it was.
    length: usize,
    reply: [u8; HEADER + ANSWER],
    replied: usize,
}

impl Default for Slot {
    fn default() -> Self {
        Self::new()
    }
}

impl Slot {
    pub const fn new() -> Self {
        Self {
            card: Card::Absent,
            parameters: Parameters::FIRST,
            work: Work::None,
            abort: Abort::None,
            header: [0; HEADER],
            heard: 0,
            data: [0; COMMAND],
            length: 0,
            reply: [0; HEADER + ANSWER],
            replied: 0,
        }
    }

    /// Puts a card in that says this when it gets power. It has none yet.
    pub fn insert(&mut self, answer_to_reset: &'static [u8]) {
        debug_assert!(answer_to_reset.len() <= ANSWER);
        self.card = Card::Off(answer_to_reset);
        self.work = Work::None;
    }

    pub fn remove(&mut self) {
        self.card = Card::Absent;
        self.work = Work::None;
    }

    /// The computer began again, so nothing from before counts. The card stays, without power.
    pub fn restart(&mut self) {
        if let Card::On(says) = self.card {
            self.card = Card::Off(says);
        }
        (self.work, self.abort, self.heard) = (Work::None, Abort::None, 0);
    }

    /// Each packet has to come alone, as one that is not full is the end of its message.
    pub fn hear(&mut self, packet: &[u8]) -> Does {
        // Only the end of a message that is as long as its packets, which was already heard.
        if packet.is_empty() && self.heard == 0 {
            return Does::Nothing;
        }
        // What the card has to read is not written over.
        let keeps = !matches!(self.work, Work::Waits(_));
        for byte in packet {
            if let Some(to) = self.header.get_mut(self.heard) {
                *to = *byte;
            } else if let Some(to) = self.data.get_mut(self.heard - HEADER).filter(|_| keeps) {
                *to = *byte;
            }
            self.heard = self.heard.saturating_add(1);
        }
        let is_over = packet.len() < PACKET;
        if self.heard < HEADER {
            // Nobody knows what it was, so there is nothing to answer.
            if is_over {
                self.heard = 0;
            }
            return Does::Nothing;
        }
        let [_, length @ .., _, _, _, _, _] = self.header;
        let length = u32::from_le_bytes(length) as usize;
        let heard = self.heard - HEADER;
        if heard < length && !is_over {
            return Does::Nothing;
        }
        self.heard = 0;
        self.obey(length, heard >= length)
    }

    fn obey(&mut self, length: usize, is_whole: bool) -> Does {
        let [kind, _, _, _, _, slot, number, one, ..] = self.header;
        let tag = Tag { slot, number };
        let done = match () {
            () if slot != 0 => Err(Error::SLOT),
            () if !is_whole => Err(Error::LENGTH),
            () if kind == 0x72 => return self.abort_in_message(tag),
            () if matches!(self.abort, Abort::OnControl(_) | Abort::InMessage(_)) => Err(Error::ABORTED),
            // Whether a card is there can always be asked. The rest waits for the card.
            () if self.work != Work::None && kind != 0x65 => Err(Error::BUSY),
            () => match kind {
                0x62 => return self.turn_on(tag, one),
                0x63 => {
                    self.restart();
                    Ok(())
                }
                0x65 => Ok(()),
                0x6F => match self.command(length) {
                    Ok(()) => {
                        self.work = Work::Waits(tag);
                        return Does::Command;
                    }
                    Err(error) => Err(error),
                },
                0x6C => self.has_power(),
                0x6D => self.has_power().map(|()| self.parameters = Parameters::FIRST),
                0x61 => self.set(one, length),
                _ => Err(Error::UNKNOWN),
            },
        };
        self.finish(Kind::of(kind), tag, done)
    }

    fn command(&mut self, length: usize) -> Result<(), Error> {
        self.has_power()?;
        if length == 0 {
            return Err(Error::LENGTH);
        }
        self.length = length;
        Ok(())
    }

    fn set(&mut self, protocol: u8, length: usize) -> Result<(), Error> {
        self.has_power()?;
        self.parameters = Parameters::read(protocol, self.data.get(..length).ok_or(Error::LENGTH)?)?;
        Ok(())
    }

    const fn has_power(&self) -> Result<(), Error> {
        match self.card {
            Card::On(_) => Ok(()),
            Card::Off(_) | Card::Absent => Err(Error::MUTE),
        }
    }

    fn turn_on(&mut self, tag: Tag, voltage: u8) -> Does {
        let says = match self.card {
            Card::Absent => return self.finish(Kind::Data, tag, Err(Error::MUTE)),
            // The reader chooses, or 5 V.
            _ if voltage > 1 => return self.finish(Kind::Data, tag, Err(Error::VOLTAGE)),
            Card::Off(says) | Card::On(says) => says,
        };
        self.card = Card::On(says);
        self.parameters = Parameters::FIRST;
        self.write(Kind::Data, tag, Ok(()), 0, says)
    }

    /// `value` is that of the request [`ABORT`]: the slot, and above it the number of the message.
    pub fn abort(&mut self, value: u16) -> Does {
        let [slot, number] = value.to_le_bytes();
        if slot != 0 {
            return Does::Nothing;
        }
        self.work = Work::None;
        match self.abort {
            Abort::InMessage(tag) if tag.number == number => {
                self.abort = Abort::None;
                self.finish(Kind::Status, tag, Ok(()))
            }
            _ => {
                self.abort = Abort::OnControl(number);
                Does::Nothing
            }
        }
    }

    fn abort_in_message(&mut self, tag: Tag) -> Does {
        self.work = Work::None;
        if self.abort == Abort::OnControl(tag.number) {
            self.abort = Abort::None;
            return self.finish(Kind::Status, tag, Ok(()));
        }
        self.abort = Abort::InMessage(tag);
        Does::Nothing
    }

    /// Gives how long the command is that waits for the card, whose start is now in `into`, and nothing when none waits.
    pub fn take(&mut self, into: &mut [u8]) -> Option<usize> {
        let Work::Waits(tag) = self.work else { return None };
        self.work = Work::Thinks(tag);
        let here = &self.data[..self.length.min(COMMAND)];
        into.iter_mut().zip(here).for_each(|(to, byte)| *to = *byte);
        Some(self.length)
    }

    /// What the card says to the command that it took. Nobody waits for it when the computer gave up.
    pub fn answer(&mut self, answer: &[u8]) -> Does {
        let Work::Thinks(tag) = self.work else { return Does::Nothing };
        self.work = Work::None;
        if answer.len() > ANSWER {
            return self.finish(Kind::Data, tag, Err(Error::HARDWARE));
        }
        self.write(Kind::Data, tag, Ok(()), 0, answer)
    }

    /// What goes to the computer. When the last packet is full, an empty one has to follow it.
    pub fn reply(&self) -> &[u8] {
        &self.reply[..self.replied]
    }

    fn finish(&mut self, kind: Kind, tag: Tag, done: Result<(), Error>) -> Does {
        match kind {
            Kind::Parameters if done.is_ok() => {
                let parameters = self.parameters;
                self.write(kind, tag, done, parameters.protocol(), parameters.bytes())
            }
            // The clock of a card only runs while it has power.
            Kind::Status => self.write(kind, tag, done, u8::from(self.has_power().is_err()), &[]),
            _ => self.write(kind, tag, done, 0, &[]),
        }
    }

    fn write(&mut self, kind: Kind, tag: Tag, done: Result<(), Error>, last: u8, data: &[u8]) -> Does {
        let card = match self.card {
            _ if tag.slot != 0 => 2,
            Card::On(_) => 0,
            Card::Off(_) => 1,
            Card::Absent => 2,
        };
        let (failed, error) = done.map_or_else(|error| (0x40, error.0), |()| (0, 0));
        let [a, b, c, d] = (data.len() as u32).to_le_bytes();
        let header = [kind as u8, a, b, c, d, tag.slot, tag.number, failed | card, error, last];
        self.reply[..HEADER].copy_from_slice(&header);
        self.reply[HEADER..HEADER + data.len()].copy_from_slice(data);
        self.replied = HEADER + data.len();
        Does::Reply
    }
}
