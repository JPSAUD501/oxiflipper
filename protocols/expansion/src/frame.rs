// SPDX-License-Identifier: GPL-3.0-only

use core::ops::Deref;

/// The most bytes that one frame carries.
pub const MOST: usize = 64;
/// The kind, the length, what it carries and the checksum.
const LONGEST: usize = 1 + 1 + MOST + 1;

const HEARTBEAT: u8 = 1;
const STATUS: u8 = 2;
const SPEED: u8 = 3;
const CONTROL: u8 = 4;
const DATA: u8 = 5;

/// All that one side can say to the other.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Frame {
    /// The module is still there. The Flipper says it back.
    Heartbeat,
    /// What came of the last frame.
    Status(Status),
    /// The speed that the module wants, in baud.
    Speed(u32),
    Control(Control),
    Data(Data),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Status {
    Done = 0,
    Failed = 1,
    /// The Flipper cannot speak at that speed.
    WrongSpeed = 2,
}

/// What a module can ask for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Control {
    OpenSession = 0,
    CloseSession = 1,
    /// The 5 V of the header. While a session is open, only the messages in it switch them.
    PowerOn = 2,
    PowerOff = 3,
}

/// Up to 64 bytes of a session.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Data {
    bytes: [u8; MOST],
    length: u8,
}

/// A frame as it goes over the line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Packet {
    bytes: [u8; LONGEST],
    length: u8,
}

/// Why something that came is not a frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fault {
    /// No frame starts with this byte.
    Kind,
    /// It says that it carries more than a frame can.
    Length,
    Checksum,
    /// The checksum holds, and there is no such status or control.
    Content,
}

/// Puts frames together, byte by byte.
#[derive(Clone, Debug)]
pub struct Reader {
    bytes: [u8; LONGEST],
    length: usize,
}

impl Frame {
    pub fn packet(&self) -> Packet {
        let mut packet = Packet { bytes: [0; LONGEST], length: 0 };
        match self {
            Self::Heartbeat => packet.push(&[HEARTBEAT]),
            Self::Status(status) => packet.push(&[STATUS, *status as u8]),
            Self::Speed(speed) => {
                packet.push(&[SPEED]);
                packet.push(&speed.to_le_bytes());
            }
            Self::Control(control) => packet.push(&[CONTROL, *control as u8]),
            Self::Data(data) => {
                packet.push(&[DATA, data.length]);
                packet.push(data);
            }
        }
        packet.push(&[checksum(&packet)]);
        packet
    }

    /// Reads the bytes before a checksum that holds.
    fn of(bytes: &[u8]) -> Option<Self> {
        Some(match *bytes {
            [HEARTBEAT] => Self::Heartbeat,
            [STATUS, 0] => Self::Status(Status::Done),
            [STATUS, 1] => Self::Status(Status::Failed),
            [STATUS, 2] => Self::Status(Status::WrongSpeed),
            [SPEED, a, b, c, d] => Self::Speed(u32::from_le_bytes([a, b, c, d])),
            [CONTROL, 0] => Self::Control(Control::OpenSession),
            [CONTROL, 1] => Self::Control(Control::CloseSession),
            [CONTROL, 2] => Self::Control(Control::PowerOn),
            [CONTROL, 3] => Self::Control(Control::PowerOff),
            [DATA, _, ref data @ ..] => Self::Data(Data::first_of(data)),
            _ => return None,
        })
    }
}

impl Data {
    /// The first 64 bytes, or all if there are fewer.
    pub fn first_of(bytes: &[u8]) -> Self {
        let length = bytes.len().min(MOST);
        let mut data = Self { bytes: [0; MOST], length: length as u8 };
        data.bytes[..length].copy_from_slice(&bytes[..length]);
        data
    }
}

impl Deref for Data {
    type Target = [u8];

    fn deref(&self) -> &[u8] {
        &self.bytes[..usize::from(self.length)]
    }
}

impl Packet {
    fn push(&mut self, bytes: &[u8]) {
        let start = usize::from(self.length);
        self.bytes[start..start + bytes.len()].copy_from_slice(bytes);
        self.length += bytes.len() as u8;
    }
}

impl Deref for Packet {
    type Target = [u8];

    fn deref(&self) -> &[u8] {
        &self.bytes[..usize::from(self.length)]
    }
}

impl Reader {
    pub const fn new() -> Self {
        Self { bytes: [0; LONGEST], length: 0 }
    }

    /// Gives the frame once its last byte came. After a fault the next byte starts a new one.
    pub fn read(&mut self, byte: u8) -> Result<Option<Frame>, Fault> {
        self.bytes[self.length] = byte;
        self.length += 1;
        let read = self.whole();
        if !matches!(read, Ok(None)) {
            self.length = 0;
        }
        read
    }

    fn whole(&self) -> Result<Option<Frame>, Fault> {
        let end = match self.bytes[..self.length] {
            [HEARTBEAT, ..] => 1,
            [STATUS | CONTROL, ..] => 1 + 1,
            [SPEED, ..] => 1 + 4,
            [DATA] => return Ok(None),
            [DATA, length, ..] if usize::from(length) <= MOST => 1 + 1 + usize::from(length),
            [DATA, ..] => return Err(Fault::Length),
            _ => return Err(Fault::Kind),
        };
        if self.length <= end {
            return Ok(None);
        }
        if checksum(&self.bytes[..end]) != self.bytes[end] {
            return Err(Fault::Checksum);
        }
        Frame::of(&self.bytes[..end]).map(Some).ok_or(Fault::Content)
    }
}

impl Default for Reader {
    fn default() -> Self {
        Self::new()
    }
}

fn checksum(bytes: &[u8]) -> u8 {
    bytes.iter().fold(0, |sum, byte| sum ^ byte)
}
