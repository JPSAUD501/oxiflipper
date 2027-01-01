// SPDX-License-Identifier: GPL-3.0-only

use core::future::Future;

use oxiflipper_calls::{Computer, KeyUse, NfcRequest, OnAir, OnBluetooth, RfidUse, WireUse, Wired, Writer};
use oxiflipper_kit::{
    Came, Part, Refusal,
    nfc::{Frame, Step},
};

/// Which questions of an app get to the [`Drivers`]. All others are [not possible](Refusal::NotPossible), whatever is in
/// them, and the code that reads them is not with who serves.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Can(u8);

impl Can {
    pub const NOTHING: Self = Self(0);
    pub const AIR: Self = Self(1);
    pub const NFC: Self = Self(1 << 1);
    pub const RFID: Self = Self(1 << 2);
    pub const CONTACT_KEY: Self = Self(1 << 3);
    pub const WIRED: Self = Self(1 << 4);
    pub const ONE_WIRE: Self = Self(1 << 5);
    pub const BLUETOOTH: Self = Self(1 << 6);
    pub const COMPUTER: Self = Self(1 << 7);
    pub const ALL: Self = Self(u8::MAX);

    /// What an app could [keep sending](Drivers::keep_sending) with.
    pub(crate) const SENDS: Self = Self::AIR.or(Self::NFC).or(Self::RFID).or(Self::CONTACT_KEY);

    pub const fn or(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    pub(crate) const fn and(self, other: Self) -> Self {
        Self(self.0 & other.0)
    }

    pub(crate) const fn without(self, other: Self) -> Self {
        Self(self.0 & !other.0)
    }

    pub(crate) const fn has(self, other: Self) -> bool {
        self.and(other).0 != 0
    }

    /// Who may have something of this part.
    pub(crate) const fn of(part: Part) -> Self {
        match part {
            Part::Infrared | Part::SubGhz => Self::AIR,
            Part::Nfc => Self::NFC,
            Part::Rfid => Self::RFID,
            Part::ContactKey => Self::CONTACT_KEY,
            // What the radio hears or sends may come out of a pin.
            Part::Pins => Self::WIRED.or(Self::AIR),
            Part::I2c | Part::Spi | Part::Serial | Part::Power => Self::WIRED,
            Part::OneWire => Self::ONE_WIRE,
            Part::Usb | Part::Terminal | Part::Session => Self::COMPUTER,
            Part::Bluetooth | Part::Beacon => Self::BLUETOOTH,
        }
    }
}

/// The radios, the readers, the cable and the pins, as whoever has their drivers gives them to an app. The app names what
/// it wants as a value, and only what it may do, and what can be done at all, gets here.
///
/// Whether something else has the part is for whoever is here to know, and so are the limits of the place and of the time.
/// Whoever is here also ends what goes on when the person leaves it, as [`Nature`](oxiflipper_kit::Nature) says, which
/// [`Window::watch`](crate::Window::watch) tells. When this is dropped, all that the app did is over.
///
/// A file in a message is a whole path from the root of the card, as [`Files::place`](crate::Files::place) gives it, and one
/// that the app may have.
///
/// What an answer has besides, as each message says, goes into `to`, which has room for the longest.
pub trait Drivers {
    const CAN: Can = Can::ALL;

    /// Ends all that the app does with this part, also what it listens to.
    fn stop(&mut self, _part: Part) -> impl Future<Output = ()> {
        async {}
    }

    /// See [`Hardware::keep_sending`](oxiflipper_kit::Hardware::keep_sending). Whether the next signal takes a key is not to
    /// know here, only that the display says all that time that it sends.
    fn keep_sending(&mut self, _part: Part) -> impl Future<Output = Result<(), Refusal>> {
        async { Err(Refusal::NotPossible) }
    }

    /// The infrared light and the radio below 1 GHz. What `goes_on` is kept here until the last piece.
    ///
    /// An app that makes its signal meanwhile is asked for the pulses of it with [`Window::pulses`](crate::Window::pulses).
    fn air(&mut self, _ask: OnAir<'_>, _to: &mut Writer<'_>) -> impl Future<Output = Result<(), Refusal>> {
        async { Err(Refusal::NotPossible) }
    }

    /// Begins something with cards of 13.56 MHz, or gives what the app has ready. It is never one of the two that have a call
    /// of their own here.
    fn nfc(&mut self, _ask: NfcRequest<'_>) -> impl Future<Output = Result<(), Refusal>> {
        async { Err(Refusal::NotPossible) }
    }

    /// [`NfcRequest::Send`] and [`NfcRequest::Reset`]. The step is one that [is done](Came::is_done).
    fn nfc_step(&mut self, _step: Step<'_>, _into: &mut Frame) -> impl Future<Output = Result<Came, Refusal>> {
        async { Err(Refusal::NotPossible) }
    }

    /// The antenna of 125 kHz. What comes in pieces is kept here, up to [`WAVES`](oxiflipper_kit::WAVES), and goes out with
    /// the last one. What locks something of a blank was asked for before, as far as the gaps of one call say it: so the
    /// field is on for longer than any chip counts before the first of them.
    fn rfid(&mut self, _ask: RfidUse<'_>) -> impl Future<Output = Result<(), Refusal>> {
        async { Err(Refusal::NotPossible) }
    }

    /// The keys that are held to a reader.
    fn contact_key(&mut self, _ask: KeyUse<'_>, _to: &mut Writer<'_>) -> impl Future<Output = Result<(), Refusal>> {
        async { Err(Refusal::NotPossible) }
    }

    /// The pins on top, the buses on them and the 5 V.
    fn wired(&mut self, _ask: Wired<'_>, _to: &mut Writer<'_>) -> impl Future<Output = Result<(), Refusal>> {
        async { Err(Refusal::NotPossible) }
    }

    /// The chips on one wire, and the one that the device is.
    fn one_wire(&mut self, _ask: WireUse<'_>, _to: &mut Writer<'_>) -> impl Future<Output = Result<(), Refusal>> {
        async { Err(Refusal::NotPossible) }
    }

    /// The cable, the terminal, the remote control and the program that leads the app. See
    /// [`answer_computer`](oxiflipper_calls::answer_computer).
    fn computer(&mut self, _ask: Computer<'_>, _to: &mut Writer<'_>) -> impl Future<Output = Result<(), Refusal>> {
        async { Err(Refusal::NotPossible) }
    }

    /// See [`answer_bluetooth`](oxiflipper_calls::answer_bluetooth).
    fn bluetooth(&mut self, _ask: OnBluetooth<'_>, _to: &mut Writer<'_>) -> impl Future<Output = Result<(), Refusal>> {
        async { Err(Refusal::NotPossible) }
    }
}
