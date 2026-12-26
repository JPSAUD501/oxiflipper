// SPDX-License-Identifier: GPL-3.0-only

//! The answer to reset (ISO 7816-3, section 8): how a card says hello, and how it wants to be spoken to.

/// How the reader and the card talk: byte by byte, or in blocks.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Protocol {
    T0,
    T1,
}

/// What a card offers. With both, T=0 comes first, and it is the one until somebody asks for the other.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Protocols {
    T0,
    T1,
    Both,
}

/// The hello of a card, which is always a valid one.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Atr {
    bytes: [u8; Self::LONGEST],
    length: usize,
    first: Protocol,
    offers_t0: bool,
    offers_t1: bool,
    asks: Asks,
}

/// Why bytes are not the hello of a card.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum AtrFault {
    /// It begins with neither 3B nor 3F.
    Start,
    /// It is shorter or longer than it says, or than one can be.
    Length,
    /// The sum at its end is wrong.
    Check,
    /// It offers neither T=0 nor T=1.
    Protocol,
}

/// What the card asks for, or the usual where it says nothing.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Asks {
    /// The two rates that make the speed: the first byte TA.
    speed: u8,
    /// The first byte TC.
    guard_time: u8,
    /// How long T=0 waits: the second byte TC.
    waiting_t0: u8,
    /// How long T=1 waits for a block and for a byte: the first byte TB that is for it alone.
    waiting_t1: u8,
    /// How many bytes the card takes in a block of T=1: the first byte TA that is for it alone.
    block: u8,
    /// Whether the blocks of T=1 end with a CRC: the first byte TC that is for it alone.
    has_crc: bool,
}

/// How the reader talks with the card, as a computer reads it and sets it: 5 bytes for T=0 and 7 for T=1.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Parameters {
    pub protocol: Protocol,
    bytes: [u8; 7],
}

const DIRECT: u8 = 0x3B;
const INVERSE: u8 = 0x3F;

const USUAL: Asks = Asks { speed: 0x11, guard_time: 0, waiting_t0: 10, waiting_t1: 0x4D, block: 32, has_crc: false };

impl Atr {
    /// The first byte and 32 more.
    const LONGEST: usize = 33;

    /// `3B 00`: T=0, and nothing to say.
    pub const SHORTEST: Self = Self::new(Protocols::T0, &[]).expect("nothing is not too much");

    /// `about` is what the card says of itself, its historical bytes. None is when there are more than 15.
    pub const fn new(offers: Protocols, about: &[u8]) -> Option<Self> {
        if about.len() > 15 {
            return None;
        }
        let about_length = about.len() as u8;
        let (offers_t0, offers_t1) = match offers {
            Protocols::T0 => (true, false),
            Protocols::T1 => (false, true),
            Protocols::Both => (true, true),
        };
        // A byte that names a protocol follows wherever the highest bit is set.
        let (start, mut length) = match offers {
            Protocols::T0 => ([DIRECT, about_length, 0, 0], 2),
            Protocols::T1 => ([DIRECT, 0x80 | about_length, 0x01, 0], 3),
            Protocols::Both => ([DIRECT, 0x80 | about_length, 0x80, 0x01], 4),
        };
        let mut bytes = [0; Self::LONGEST];
        let mut at = 0;
        while at < length {
            bytes[at] = start[at];
            at += 1;
        }
        let mut at = 0;
        while at < about.len() {
            bytes[length] = about[at];
            length += 1;
            at += 1;
        }
        if offers_t1 {
            let mut check = 0;
            let mut at = 1;
            while at < length {
                check ^= bytes[at];
                at += 1;
            }
            bytes[length] = check;
            length += 1;
        }
        let first = if offers_t0 { Protocol::T0 } else { Protocol::T1 };
        Some(Self { bytes, length, first, offers_t0, offers_t1, asks: USUAL })
    }

    /// One that a card said, for a program that says the same.
    pub fn read(from: &[u8]) -> Result<Self, AtrFault> {
        let (&start, rest) = from.split_first().ok_or(AtrFault::Length)?;
        if ![DIRECT, INVERSE].contains(&start) {
            return Err(AtrFault::Start);
        }
        let mut bytes = [0; Self::LONGEST];
        bytes.get_mut(..from.len()).ok_or(AtrFault::Length)?.copy_from_slice(from);

        let mut left = rest.iter().copied();
        let mut next = || left.next().ok_or(AtrFault::Length);
        let format = next()?;
        let mut asks = USUAL;
        let (mut offers_t0, mut offers_t1, mut has_check) = (false, false, false);
        let mut first = None;
        // The first two groups of TA, TB, TC and TD are for any protocol, and each later one is for the protocol that was
        // named before it. Only its first group counts.
        let mut group = 1;
        let mut protocol = 0;
        let mut is_t1_known = false;
        let mut has = format >> 4;
        loop {
            let is_for_t1 = group > 2 && protocol == 1 && !is_t1_known;
            is_t1_known |= is_for_t1;
            if has & 1 != 0 {
                match next()? {
                    speed if group == 1 => asks.speed = speed,
                    block if is_for_t1 => asks.block = block,
                    _ => {}
                }
            }
            if has & 2 != 0 {
                match next()? {
                    waiting if is_for_t1 => asks.waiting_t1 = waiting,
                    _ => {}
                }
            }
            if has & 4 != 0 {
                match next()? {
                    guard_time if group == 1 => asks.guard_time = guard_time,
                    waiting if group == 2 => asks.waiting_t0 = waiting,
                    check if is_for_t1 => asks.has_crc = check & 1 != 0,
                    _ => {}
                }
            }
            if has & 8 == 0 {
                break;
            }
            let named = next()?;
            (has, protocol) = (named >> 4, named & 0x0F);
            group += 1;
            has_check |= protocol != 0;
            offers_t0 |= protocol == 0;
            offers_t1 |= protocol == 1;
            first = first.or(Protocol::numbered(protocol));
        }
        // A card that names no protocol talks T=0.
        if group == 1 {
            (offers_t0, first) = (true, Some(Protocol::T0));
        }
        let first = first.ok_or(AtrFault::Protocol)?;
        if left.len() != usize::from(format & 0x0F) + usize::from(has_check) {
            return Err(AtrFault::Length);
        }
        if has_check && rest.iter().fold(0, |sum, byte| sum ^ byte) != 0 {
            return Err(AtrFault::Check);
        }
        Ok(Self { bytes, length: from.len(), first, offers_t0, offers_t1, asks })
    }

    pub fn bytes(&self) -> &[u8] {
        self.bytes.get(..self.length).unwrap_or_default()
    }

    pub const fn offers(&self, protocol: Protocol) -> bool {
        match protocol {
            Protocol::T0 => self.offers_t0,
            Protocol::T1 => self.offers_t1,
        }
    }

    /// How a reader talks with this card until somebody asks for something else.
    pub(crate) const fn parameters(&self) -> Parameters {
        let asks = self.asks;
        let convention = if self.bytes[0] == INVERSE { 0b10 } else { 0 };
        let bytes = match self.first {
            Protocol::T0 => [asks.speed, convention, asks.guard_time, asks.waiting_t0, 0, 0, 0],
            Protocol::T1 => {
                let check = 0x10 | convention | asks.has_crc as u8;
                [asks.speed, check, asks.guard_time, asks.waiting_t1, 0, asks.block, 0]
            }
        };
        Parameters { protocol: self.first, bytes }
    }
}

impl Protocol {
    /// As both documents number them.
    pub(crate) const fn number(self) -> u8 {
        match self {
            Self::T0 => 0,
            Self::T1 => 1,
        }
    }

    pub(crate) const fn numbered(number: u8) -> Option<Self> {
        match number {
            0 => Some(Self::T0),
            1 => Some(Self::T1),
            _ => None,
        }
    }
}

impl Parameters {
    const fn length(protocol: Protocol) -> usize {
        match protocol {
            Protocol::T0 => 5,
            Protocol::T1 => 7,
        }
    }

    /// None is when `length`, which is how much of the bytes counts, is not that of the protocol.
    pub fn read(protocol: Protocol, bytes: [u8; 7], length: usize) -> Option<Self> {
        (length == Self::length(protocol)).then_some(Self { protocol, bytes })
    }

    pub fn bytes(&self) -> &[u8] {
        self.bytes.get(..Self::length(self.protocol)).unwrap_or_default()
    }
}
