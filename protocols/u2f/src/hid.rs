// SPDX-License-Identifier: GPL-3.0-only

/// What goes over the cable at once, in either direction.
pub type Packet = [u8; 64];

/// How the interface describes itself to the computer: the usage page of FIDO, and 64 bytes each way. Programs look for
/// the first five bytes, and not for who made the device.
pub const REPORT_MAP: [u8; 34] = [
    0x06, 0xD0, 0xF1, 0x09, 0x01, 0xA1, 0x01, // Usage page FIDO, usage U2F, collection
    0x09, 0x20, 0x15, 0x00, 0x26, 0xFF, 0x00, 0x75, 0x08, 0x95, 0x40, 0x81, 0x02, // In: 64 numbers of 8 bits
    0x09, 0x21, 0x15, 0x00, 0x26, 0xFF, 0x00, 0x75, 0x08, 0x95, 0x40, 0x91, 0x02, // Out: the same
    0xC0,
];

/// The longest message there is: what one packet and 128 that follow it can carry.
pub const LONGEST: usize = FIRST + 128 * NEXT;
/// What fits in the first packet of a message, after the channel, the command and the length.
const FIRST: usize = 64 - 7;
/// What fits in each that follows, after the channel and its place.
const NEXT: usize = 64 - 5;

/// How long the rest of a message may take to come, in milliseconds. Google's test of a key wants an error after 400 at
/// the least and after 1000 at the most.
const REST: u64 = 500;
/// Nobody may have the key alone for longer than this, in seconds.
const LONGEST_LOCK: u8 = 10;

/// Every program on the computer can use this one, to be given its own.
const EVERYONE: u32 = u32::MAX;

const PING: u8 = 0x01;
const MESSAGE: u8 = 0x03;
const LOCK: u8 = 0x04;
const INIT: u8 = 0x06;
const WINK: u8 = 0x08;
const ERROR: u8 = 0x3F;

/// The version of this protocol.
const VERSION: u8 = 2;
/// The version of the device, which is upstream's, since programs may have learned it.
const DEVICE: [u8; 3] = [1, 0, 1];
/// It can wink and be locked. It takes U2F messages and none of CTAP2.
const ABILITIES: u8 = 0x01 | 0x02;

#[derive(Clone, Copy)]
#[repr(u8)]
enum Refusal {
    UnknownCommand = 0x01,
    WrongParameter = 0x02,
    WrongLength = 0x03,
    WrongOrder = 0x04,
    TooLate = 0x05,
    Busy = 0x06,
    WrongChannel = 0x0B,
}

/// U2F over USB ("FIDO U2F HID Protocol v1.2"), for any number of programs that share the cable.
///
/// Packets go in with the time in milliseconds, of a clock that never goes back, and answers come out. One message is
/// taken at a time, so a program that sends another meanwhile is told to try later.
pub struct Hid {
    buffer: [u8; LONGEST],
    arriving: Option<Arriving>,
    lock: Option<Lock>,
    next_channel: u32,
}

/// A message of which some packets are still missing.
#[derive(Clone, Copy)]
struct Arriving {
    channel: u32,
    command: Command,
    length: usize,
    received: usize,
    next: u8,
    /// When its last packet came.
    heard: u64,
}

#[derive(Clone, Copy)]
struct Lock {
    channel: u32,
    /// It starts over with every message of its channel, as Google's test of a key expects.
    length: u64,
    until: u64,
}

/// What a program can send besides asking for a channel.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Command {
    Ping,
    Message,
    Lock,
    Wink,
}

/// What came of a packet.
pub enum Received<'a> {
    /// More has to come, or it is nothing for us.
    Nothing,
    Answer(Packets<'a>),
    /// A program wants the person to see which key this is. Its answer goes out in any case.
    Wink(Packets<'a>),
    Message(Message<'a>),
}

/// A message for the key. Its answer takes its place.
pub struct Message<'a> {
    channel: u32,
    pub room: &'a mut [u8; LONGEST],
    pub length: usize,
}

/// An answer, packet by packet.
pub struct Packets<'a> {
    first: Option<Packet>,
    channel: u32,
    rest: &'a [u8],
    place: u8,
}

impl Hid {
    /// `channel` is the first number to give out. It should be another each time, so that a program that was there before
    /// the cable was pulled does not end up on the channel of a new one.
    pub const fn new(channel: u32) -> Self {
        Self { buffer: [0; LONGEST], arriving: None, lock: None, next_channel: channel }
    }

    /// The same as a new one, in its place, because that one is large.
    pub fn restart(&mut self, channel: u32) {
        (self.arriving, self.lock, self.next_channel) = (None, None, channel);
    }

    /// The room for messages, for something else before the first of them, such as
    /// [`Token::open`](crate::Token::open). A message that is still arriving is lost.
    pub fn room(&mut self) -> &mut [u8; LONGEST] {
        self.arriving = None;
        &mut self.buffer
    }

    /// When to call [`tick`](Self::tick), if no packet comes before.
    pub fn wakes_at(&self) -> Option<u64> {
        self.arriving.map(|arriving| arriving.heard + REST)
    }

    /// Gives up on a message whose rest did not come. A packet that waited in the cable while the key was at work is
    /// not late: whoever has the cable takes those out first.
    pub fn tick(&mut self, now: u64) -> Option<Packet> {
        let late = self.arriving.take_if(|arriving| now >= arriving.heard + REST)?;
        Some(refusal(late.channel, Refusal::TooLate))
    }

    /// Takes a packet. One that came shorter is filled with zeros.
    pub fn receive(&mut self, packet: &Packet, now: u64) -> Received<'_> {
        let [c0, c1, c2, c3, kind, ..] = *packet;
        let channel = u32::from_be_bytes([c0, c1, c2, c3]);
        self.lock.take_if(|lock| now >= lock.until);
        let received = if kind & 0x80 == 0 {
            self.go_on(channel, kind, &packet[5..], now)
        } else {
            let length = usize::from(u16::from_be_bytes([packet[5], packet[6]]));
            self.begin(channel, kind & 0x7F, length, &packet[7..], now)
        };
        match received {
            Ok(None) => Received::Nothing,
            Ok(Some(whole)) => self.carry_out(whole, now),
            Err(packet) => Received::Answer(Packets::one(packet)),
        }
    }

    /// A packet that starts something. What it can already be answered with comes as an error.
    fn begin(
        &mut self,
        channel: u32,
        command: u8,
        length: usize,
        data: &[u8],
        now: u64,
    ) -> Result<Option<Arriving>, Packet> {
        let refuse = |why| Err(refusal(channel, why));
        if channel == 0 || (channel == EVERYONE && command != INIT) {
            return refuse(Refusal::WrongChannel);
        }
        let is_same = self.arriving.is_some_and(|arriving| arriving.channel == channel);
        if command == INIT {
            // It is how a program starts over, so it works at any time and what the same one had sent is forgotten.
            if is_same {
                self.arriving = None;
            }
            if length != 8 {
                return refuse(Refusal::WrongLength);
            }
            let given = if channel == EVERYONE { self.new_channel() } else { channel };
            let mut answer = [0; 17];
            answer[..8].copy_from_slice(&data[..8]);
            answer[8..12].copy_from_slice(&given.to_be_bytes());
            answer[12] = VERSION;
            answer[13..16].copy_from_slice(&DEVICE);
            answer[16] = ABILITIES;
            return Err(first_packet(channel, INIT, &answer, answer.len()));
        }
        if is_same {
            self.arriving = None;
            return refuse(Refusal::WrongOrder);
        }
        if self.arriving.is_some() || self.lock.is_some_and(|lock| lock.channel != channel) {
            return refuse(Refusal::Busy);
        }
        let command = match command {
            PING => Command::Ping,
            MESSAGE => Command::Message,
            LOCK => Command::Lock,
            WINK => Command::Wink,
            _ => return refuse(Refusal::UnknownCommand),
        };
        let fits = match command {
            Command::Ping | Command::Message => length <= LONGEST,
            Command::Lock => length == 1,
            Command::Wink => length == 0,
        };
        if !fits {
            return refuse(Refusal::WrongLength);
        }
        let received = length.min(FIRST);
        self.buffer[..received].copy_from_slice(&data[..received]);
        Ok(self.keep(Arriving { channel, command, length, received, next: 0, heard: now }))
    }

    /// A packet that follows another. One that follows nothing is left over from a message that was refused.
    fn go_on(&mut self, channel: u32, place: u8, data: &[u8], now: u64) -> Result<Option<Arriving>, Packet> {
        let Some(mut arriving) = self.arriving.take_if(|arriving| arriving.channel == channel) else {
            return Ok(None);
        };
        if place != arriving.next {
            return Err(refusal(channel, Refusal::WrongOrder));
        }
        let room = &mut self.buffer[arriving.received..arriving.length];
        let length = room.len().min(NEXT);
        room[..length].copy_from_slice(&data[..length]);
        arriving.received += length;
        arriving.next += 1;
        arriving.heard = now;
        Ok(self.keep(arriving))
    }

    /// Gives a message back when it is whole.
    fn keep(&mut self, arriving: Arriving) -> Option<Arriving> {
        if arriving.received == arriving.length {
            return Some(arriving);
        }
        self.arriving = Some(arriving);
        None
    }

    fn carry_out(&mut self, whole: Arriving, now: u64) -> Received<'_> {
        let Arriving { channel, command, length, .. } = whole;
        if let Some(lock) = &mut self.lock
            && lock.channel == channel
        {
            lock.until = now + lock.length;
        }
        match command {
            Command::Ping => Received::Answer(Packets::new(channel, PING, &self.buffer[..length])),
            Command::Message => Received::Message(Message { channel, room: &mut self.buffer, length }),
            Command::Wink => Received::Wink(Packets::new(channel, WINK, &[])),
            Command::Lock => {
                let seconds = self.buffer[0];
                if seconds > LONGEST_LOCK {
                    return Received::Answer(Packets::one(refusal(channel, Refusal::WrongParameter)));
                }
                let length = 1000 * u64::from(seconds);
                self.lock = (seconds > 0).then_some(Lock { channel, length, until: now + length });
                Received::Answer(Packets::new(channel, LOCK, &[]))
            }
        }
    }

    fn new_channel(&mut self) -> u32 {
        while [0, EVERYONE].contains(&self.next_channel) {
            self.next_channel = self.next_channel.wrapping_add(1);
        }
        let channel = self.next_channel;
        self.next_channel = channel.wrapping_add(1);
        channel
    }
}

impl<'a> Message<'a> {
    /// Sends the first bytes of the room.
    pub fn answer(self, length: usize) -> Packets<'a> {
        let room: &'a [u8] = self.room;
        Packets::new(self.channel, MESSAGE, &room[..length.min(LONGEST)])
    }
}

impl<'a> Packets<'a> {
    fn new(channel: u32, command: u8, data: &'a [u8]) -> Self {
        let (now, rest) = data.split_at(data.len().min(FIRST));
        Self { first: Some(first_packet(channel, command, now, data.len())), channel, rest, place: 0 }
    }

    fn one(packet: Packet) -> Self {
        Self { first: Some(packet), channel: 0, rest: &[], place: 0 }
    }
}

impl Iterator for Packets<'_> {
    type Item = Packet;

    fn next(&mut self) -> Option<Packet> {
        if let Some(first) = self.first.take() {
            return Some(first);
        }
        if self.rest.is_empty() {
            return None;
        }
        let (now, rest) = self.rest.split_at(self.rest.len().min(NEXT));
        let mut packet = [0; 64];
        packet[..4].copy_from_slice(&self.channel.to_be_bytes());
        packet[4] = self.place;
        packet[5..5 + now.len()].copy_from_slice(now);
        self.place += 1;
        self.rest = rest;
        Some(packet)
    }
}

fn first_packet(channel: u32, command: u8, data: &[u8], length: usize) -> Packet {
    let mut packet = [0; 64];
    packet[..4].copy_from_slice(&channel.to_be_bytes());
    packet[4] = 0x80 | command;
    packet[5..7].copy_from_slice(&(length as u16).to_be_bytes());
    packet[7..7 + data.len()].copy_from_slice(data);
    packet
}

fn refusal(channel: u32, why: Refusal) -> Packet {
    first_packet(channel, ERROR, &[why as u8], 1)
}
