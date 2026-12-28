// SPDX-License-Identifier: GPL-3.0-only

//! What went over a bus, as `candump -l` of Linux writes it, with one message on each line:
//! `(1700000000.100000) can0 2C1#A03F38FF`.

use crate::Id;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Message {
    pub id: Id,
    bytes: [u8; Message::LONGEST],
    length: u8,
}

/// What a line has.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Entry {
    /// The time is in microseconds, from whenever the log counts.
    Message {
        time: u64,
        message: Message,
    },
    /// Somebody asks for a message, which has no value in it.
    Request,
    /// A message of CAN FD, which can have 64 bytes.
    Fd,
    Empty,
    /// An error of the bus, or no line of such a log.
    Other,
}

impl Message {
    pub const LONGEST: usize = 8;

    /// None when it is too long.
    pub fn new(id: Id, bytes: &[u8]) -> Option<Self> {
        let mut message = Self { id, bytes: [0; Self::LONGEST], length: bytes.len() as u8 };
        message.bytes.get_mut(..bytes.len())?.copy_from_slice(bytes);
        Some(message)
    }

    pub fn bytes(&self) -> &[u8] {
        &self.bytes[..usize::from(self.length)]
    }
}

impl Entry {
    pub fn read(line: &[u8]) -> Self {
        let line = line.trim_ascii();
        if line.is_empty() { Self::Empty } else { read(line).unwrap_or(Self::Other) }
    }
}

fn read(line: &[u8]) -> Option<Entry> {
    let mut words = str::from_utf8(line).ok()?.split_ascii_whitespace();
    let time = time_of(words.next()?.strip_prefix('(')?.strip_suffix(')')?)?;
    let _interface = words.next()?;
    let (id, data) = words.next()?.split_once('#')?;
    if !matches!(id.len(), 3 | 8) || id.starts_with("0x") {
        return None;
    }
    let id = Id::from_hex(id).ok()?;
    if data.starts_with('#') {
        return Some(Entry::Fd);
    }
    if data.starts_with(['R', 'r']) {
        return Some(Entry::Request);
    }
    // After all 8 bytes there may be a `_` and a length above 8, which adds none.
    let data = data.split_once('_').map_or(data, |(data, _)| data);
    let (mut bytes, mut count) = ([0; Message::LONGEST], 0);
    let mut digits = data.chars().filter(|letter| *letter != '.');
    while let Some(high) = digits.next() {
        *bytes.get_mut(count)? = (high.to_digit(16)? << 4 | digits.next()?.to_digit(16)?) as u8;
        count += 1;
    }
    Some(Entry::Message { time, message: Message::new(id, &bytes[..count])? })
}

fn time_of(text: &str) -> Option<u64> {
    let (seconds, part) = text.split_once('.')?;
    let is_number = |text: &str| text.bytes().all(|digit| digit.is_ascii_digit());
    // Some write billionths of a second.
    if !is_number(seconds) || !is_number(part) || !matches!(part.len(), 6 | 9) {
        return None;
    }
    let micros: u64 = part.get(..6)?.parse().ok()?;
    seconds.parse::<u64>().ok()?.checked_mul(1_000_000)?.checked_add(micros)
}
