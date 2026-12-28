// SPDX-License-Identifier: GPL-3.0-only

use crate::{
    Refusal, Right,
    bluetooth::Name,
    ccid::{Atr, Status},
    hid::{DiskIdentity, Report, UsbIdentity},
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

    /// Puts the card in the reader of [`UsbRole::SmartCard`], or takes it out. It is in as the role begins. One that goes in
    /// is a new one to the computer, which hears of it.
    fn put_card(&mut self, is_in: bool) -> Result<(), Refusal>;

    /// The answer to a [`News::CardAsked`](crate::News::CardAsked): up to [`CARD_ANSWER`] bytes, and how it went.
    fn answer_card(&mut self, answer: &[u8], status: Status) -> Result<(), Refusal>;
}

/// The longest answer to a short command.
pub const CARD_ANSWER: usize = 256;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum UsbRole<'a> {
    /// A keyboard, a mouse and media keys in one, for [`Usb::press`]. None is the identity that the person chose. For a
    /// text there is [`Ask::Type`](crate::Ask::Type), which knows the layout of the computer.
    Controls(Option<UsbIdentity>),
    /// A serial port. What the computer sends comes as [`News::Bytes`](crate::News::Bytes), and what it sets the port to as
    /// [`News::Port`](crate::News::Port).
    Serial,
    /// Two of them.
    TwoSerials,
    /// A disk with what is in this file, which is an image of one. The name is as [`Files`](crate::Files) takes it. With the
    /// identity that is there by default, the computer tells one file from another by the name.
    /// [`News::Disk`](crate::News::Disk) says how much goes through, and it ends with
    /// [`Ending::Whole`](crate::Ending::Whole) when the person ejects it on the computer.
    Disk { file: &'a str, is_read_only: bool, identity: &'a DiskIdentity },
    /// Something that only the app knows.
    Class(&'a UsbClass<'a>),
    /// A reader of smart cards with a card in it, which is the app. The firmware does all that the reader does, so the app
    /// only hears [`News::CardOn`](crate::News::CardOn) and whole commands, with [`News::CardAsked`](crate::News::CardAsked).
    SmartCard(&'a SmartCard),
}

/// What a computer finds in the reader.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct SmartCard {
    /// None is the made-up one of the firmware's reader. A computer that only takes the readers that it knows needs the
    /// numbers of one of those.
    pub reader: Option<UsbIdentity>,
    /// How the card says hello when it is turned on.
    pub hello: Atr,
}

/// A device of a class of its own: a game controller, a MIDI instrument, a debugger.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct UsbClass<'a> {
    pub identity: UsbIdentity,
    /// The number of this one, by which a program finds it again. An empty one is not told.
    pub serial: Name<31>,
    /// `bcdDevice`: 0x0114 is 1.14.
    pub version: u16,
    /// The class, the subclass and the protocol of the whole device. All 0 when each interface says its own.
    pub class: [u8; 3],
    pub interfaces: &'a [UsbInterface<'a>],
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct UsbInterface<'a> {
    pub class: [u8; 3],
    /// The descriptors that the class puts after that of the interface, as they are. None of them is one of the standard,
    /// such as another interface.
    pub extra: &'a [u8],
    /// How the reports of a device for people look (HID). The firmware puts the descriptor of that class before the
    /// endpoints by itself. Empty for every other class.
    pub report: &'a [u8],
    pub endpoints: &'a [Endpoint<'a>],
    /// Some programs look for this one. An empty one is not told.
    pub name: Name<31>,
    /// How many of those after it are a part of the same thing, so that the computer gives them to one driver: 1 for the
    /// first of the two of a serial port.
    pub parts_after: u8,
    /// Whether Windows takes its own driver for any device (WinUSB), so that nobody has to install one.
    pub is_for_winusb: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Endpoint<'a> {
    /// From 1 to 7. With the direction it is there once.
    pub number: u8,
    pub way: Way,
    pub kind: EndpointKind,
    /// How many bytes a packet has, up to 64.
    pub size: u8,
    /// The descriptors that the class puts after that of the endpoint, as MIDI does. They are of the same kinds as those
    /// of [`UsbInterface::extra`].
    pub extra: &'a [u8],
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

impl<'a> UsbClass<'a> {
    /// Without a number of its own, and with a class for each interface.
    pub const fn new(identity: UsbIdentity, interfaces: &'a [UsbInterface<'a>]) -> Self {
        Self { identity, serial: Name::EMPTY, version: 0x0100, class: [0; 3], interfaces }
    }
}

impl UsbClass<'_> {
    pub const INTERFACES: usize = 8;
    /// The chip has seven numbers beside that of the device itself, each in two directions.
    pub const ENDPOINTS: usize = 14;

    fn is_possible(&self) -> bool {
        let is_joined =
            |(at, one): (usize, &UsbInterface<'_>)| usize::from(one.parts_after) < self.interfaces.len() - at;
        let endpoints = || self.interfaces.iter().flat_map(|interface| interface.endpoints);
        let is_alone = |one: &Endpoint<'_>| {
            endpoints().filter(|other| (other.number, other.way) == (one.number, one.way)).count() == 1
        };
        (1..=Self::INTERFACES).contains(&self.interfaces.len())
            && self.interfaces.iter().enumerate().all(is_joined)
            && self.interfaces.iter().all(|interface| are_of_a_class(interface.extra))
            && endpoints().all(|one| one.is_possible() && is_alone(one))
    }
}

impl<'a> UsbInterface<'a> {
    /// One by itself, for a driver that the computer has.
    pub const fn new(class: [u8; 3], extra: &'a [u8], endpoints: &'a [Endpoint<'a>]) -> Self {
        Self { class, extra, report: &[], endpoints, name: Name::EMPTY, parts_after: 0, is_for_winusb: false }
    }
}

impl Endpoint<'_> {
    /// One with packets as long as they can be.
    pub const fn new(number: u8, way: Way, kind: EndpointKind) -> Self {
        Self { number, way, kind, size: 64, extra: &[] }
    }

    fn is_possible(&self) -> bool {
        let has_size = match self.kind {
            // A cable of this speed has no others.
            EndpointKind::Bulk => matches!(self.size, 8 | 16 | 32 | 64),
            EndpointKind::Interrupt { every } => (1..=64).contains(&self.size) && every > 0,
        };
        (1..=7).contains(&self.number) && has_size && are_of_a_class(self.extra)
    }
}

/// Whether these descriptors say nothing of the device that it does not say elsewhere. They get to the computer as they are,
/// and what an app has to be allowed goes by the rest, so an interface or an endpoint here would be one that nobody saw.
fn are_of_a_class(mut bytes: &[u8]) -> bool {
    // Two bits of the kind say whether the standard, a class or a maker has it.
    const OWNER: u8 = 0x60;
    while let [length, kind, ..] = *bytes {
        let rest = bytes.get(usize::from(length)..).filter(|_| length >= 2 && kind & OWNER != 0);
        let Some(rest) = rest else { return false };
        bytes = rest;
    }
    bytes.is_empty()
}

impl UsbRole<'_> {
    /// Whether a computer could find it as it is described. If not it is [`Refusal::NotPossible`].
    pub fn is_possible(&self) -> bool {
        match self {
            Self::Class(class) => class.is_possible(),
            Self::Controls(_) | Self::Serial | Self::TwoSerials | Self::Disk { .. } | Self::SmartCard(_) => true,
        }
    }

    /// What the app has to be allowed. A device for people (HID) could type, whatever else it says that it is.
    pub fn right(&self) -> Right {
        const HID: u8 = 3;
        match self {
            Self::Controls(_) => Right::Keyboard,
            Self::Class(class)
                if class.class[0] == HID
                    || class.interfaces.iter().any(|one| one.class[0] == HID || !one.report.is_empty()) =>
            {
                Right::Keyboard
            }
            Self::Serial | Self::TwoSerials | Self::Disk { .. } | Self::Class(_) | Self::SmartCard(_) => {
                Right::Accessory
            }
        }
    }
}
