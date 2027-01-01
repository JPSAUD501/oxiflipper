// SPDX-License-Identifier: GPL-3.0-only

use core::task::{Context, Poll};

use oxiflipper_kit::Way;

use crate::Gone;

/// The control channel moves this much in each packet.
pub const CONTROL_PACKET: usize = 8;

/// The hardware of the cable. A [`Device`](crate::Device) decides with it what the computer sees, and the roles move their
/// packets through it.
///
/// Everybody who waits here is in one task, so one waker is enough for all of it.
pub trait Wires {
    /// With nothing on them that was there before. The computer sees a device until this is taken back.
    fn attach(&self, is_attached: bool);

    fn poll_event(&self, cx: &mut Context<'_>) -> Poll<Event>;

    fn control(&self, next: Control<'_>);

    /// What [came](Event::Came) on the control channel, and how long it is.
    fn received(&self, packet: &mut [u8; CONTROL_PACKET]) -> usize;

    fn take_address(&self, address: u8);

    /// The device has this endpoint from now on, and keeps so many packets in it. Nothing moves there until it is
    /// [on](Self::turn_on). One that the hardware has no room for never moves anything.
    fn open(&self, end: End, kind: Kind, size: u16, places: u8);

    /// All endpoints, which start empty.
    fn turn_on(&self, is_on: bool);

    /// Whatever the computer asks of this endpoint is refused until it is taken back. Then it starts empty.
    fn halt(&self, end: End, is_halted: bool);

    /// None when there is no such endpoint, or it is off.
    fn is_halted(&self, end: End) -> Option<bool>;

    /// Ready with the length of the next packet, or when the endpoint is off. What is too much for the room is lost.
    fn poll_read(&self, cx: &mut Context<'_>, end: End, room: &mut [u8]) -> Poll<Result<usize, Gone>>;

    /// Ready when the packet has a place, or when the endpoint is off.
    fn poll_write(&self, cx: &mut Context<'_>, end: End, packet: &[u8]) -> Poll<Result<(), Gone>>;

    /// Ready when the computer has every packet that was written there, or when the endpoint is off.
    fn poll_taken(&self, cx: &mut Context<'_>, end: End) -> Poll<Result<(), Gone>>;

    /// The signal that wakes a computer. It has to last for 1 to 15 ms.
    fn wake(&self, is_signalling: bool);
}

/// One way of an endpoint, as the computer counts them: 0x81 is the first one that goes to it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct End(pub u8);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Bulk = 2,
    Interrupt = 3,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Event {
    /// The computer starts over. Every endpoint is off.
    Reset,
    /// It asks something on the control channel, and whatever was going on there is over.
    Setup([u8; 8]),
    /// A packet for which the control channel [waited](Control::Receive).
    Came,
    /// The computer took the packet that was on the control channel.
    Taken,
    Asleep,
    Awake,
}

/// How a request goes on.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Control<'a> {
    Send {
        packet: &'a [u8],
        is_last: bool,
    },
    Receive {
        is_last: bool,
    },
    /// It was done. The computer [takes](Event::Taken) that too.
    Accept,
    Refuse,
}

impl End {
    pub const fn to_computer(number: u8) -> Self {
        Self(0x80 | number)
    }

    pub const fn from_computer(number: u8) -> Self {
        Self(number)
    }

    pub(crate) const fn new(number: u8, way: Way) -> Self {
        match way {
            Way::ToComputer => Self::to_computer(number),
            Way::FromComputer => Self::from_computer(number),
        }
    }

    pub const fn is_to_computer(self) -> bool {
        self.0 & 0x80 != 0
    }

    pub const fn number(self) -> usize {
        self.0 as usize & 0xF
    }
}
