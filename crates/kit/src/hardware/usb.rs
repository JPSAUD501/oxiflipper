// SPDX-License-Identifier: GPL-3.0-only

use crate::{
    Refusal, Right,
    hid::{Report, UsbIdentity},
};

/// What the device is to a computer, by the cable. It is one thing at a time, and the firmware's own port comes back when
/// the app is done.
///
/// [`News::Connected`](crate::News::Connected) says when a computer took it, and when it is gone. Until then
/// [`press`](Self::press) and [`send`](Self::send) are refused with [`Missing::Computer`](crate::Missing::Computer).
pub trait Usb {
    /// [`UsbRole::Controls`] [`Sends`](crate::Nature::Sends), and everything else [`Serves`](crate::Nature::Serves).
    fn be(&mut self, role: UsbRole<'_>) -> Result<(), Refusal>;

    /// Says what is pressed now, all of it. The firmware lets go of everything when the role ends, so no key stays down on
    /// the computer.
    fn press(&mut self, report: Report) -> Result<(), Refusal>;

    /// Gives this to the computer, and says how much of it there was room for. The channel is the port, from 0, or the
    /// number of the [`Endpoint`].
    fn send(&mut self, channel: u8, bytes: &[u8]) -> Result<usize, Refusal>;

    /// The answer to a [`News::Request`](crate::News::Request): what the computer asked for, nothing when it only told
    /// something, and None when the app does not know it. The computer waits for a second or more.
    fn answer(&mut self, answer: Option<&[u8]>) -> Result<(), Refusal>;
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum UsbRole<'a> {
    /// A keyboard, a mouse and media keys in one, for [`Usb::press`]. None is the identity that the person chose. For a
    /// text there is [`Ask::Type`](crate::Ask::Type), which knows the layout of the computer.
    Controls(Option<UsbIdentity>),
    /// A serial port. What the computer sends comes as [`News::Bytes`](crate::News::Bytes).
    Serial,
    /// Two of them.
    TwoSerials,
    /// A disk with what is in this file, which is an image of one. The name is as [`Files`](crate::Files) takes it.
    Disk { file: &'a str, is_read_only: bool },
    /// Something that only the app knows.
    Class(&'a UsbClass<'a>),
}

/// A device of a class of its own: a game controller, a MIDI instrument, a debugger.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct UsbClass<'a> {
    pub identity: UsbIdentity,
    /// The class, the subclass and the protocol of the whole device. All 0 when each interface says its own.
    pub class: [u8; 3],
    pub interfaces: &'a [UsbInterface<'a>],
    /// Whether Windows takes its own driver for any device (WinUSB), so that nobody has to install one.
    pub is_for_winusb: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct UsbInterface<'a> {
    pub class: [u8; 3],
    /// The descriptors that the class puts after that of the interface, as they are.
    pub extra: &'a [u8],
    pub endpoints: &'a [Endpoint],
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Endpoint {
    /// From 1 to 7. With the direction it is there once.
    pub number: u8,
    pub way: Way,
    pub kind: EndpointKind,
    /// How many bytes a packet has, up to 64.
    pub size: u8,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Way {
    ToComputer,
    FromComputer,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum EndpointKind {
    Bulk,
    /// The computer asks again after so many milliseconds.
    Interrupt {
        every: u8,
    },
}

/// What a computer asks the device itself, and not one of its endpoints. The standard ones never get to the app.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Request {
    /// `bmRequestType`: its highest bit says that the computer wants an answer.
    pub kind: u8,
    pub request: u8,
    pub value: u16,
    pub index: u16,
    /// How much the computer takes at most, or how much came with it.
    pub length: u16,
}

impl UsbRole<'_> {
    /// What the app has to be allowed. A device for people (HID) could type, whatever else it says that it is.
    pub fn right(&self) -> Right {
        const HID: u8 = 3;
        match self {
            Self::Controls(_) => Right::Keyboard,
            Self::Class(class) if class.class[0] == HID || class.interfaces.iter().any(|one| one.class[0] == HID) => {
                Right::Keyboard
            }
            Self::Serial | Self::TwoSerials | Self::Disk { .. } | Self::Class(_) => Right::Accessory,
        }
    }
}
