// SPDX-License-Identifier: GPL-3.0-only

use core::future::Future;

use oxiflipper_calls::{Computer, KeyUse, NfcRequest, OnAir, OnBluetooth, RfidUse, WireUse, Wired, Writer};
use oxiflipper_kit::{
    Came, Layer, Part, Refusal,
    nfc::{Frame, Step},
};

/// Which questions of an app get to the [`Drivers`]. All others are [not possible](Refusal::NotPossible), whatever is in
/// them, and the firmware is without the code that reads them.
#[derive(Clone, Copy, Debug)]
pub struct Can {
    pub air: bool,
    pub nfc: Cards,
    pub rfid: bool,
    pub contact_key: bool,
    pub wired: bool,
    pub one_wire: bool,
    pub bluetooth: bool,
    pub computer: bool,
}

/// How much of 13.56 MHz there is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Cards {
    Nothing,
    /// The device can be an NTAG for a phone, with [`NfcRequest::Be`], and no more.
    Ntag,
    All,
}

impl Can {
    pub const NOTHING: Self = Self {
        air: false,
        nfc: Cards::Nothing,
        rfid: false,
        contact_key: false,
        wired: false,
        one_wire: false,
        bluetooth: false,
        computer: false,
    };
    pub const ALL: Self = Self {
        air: true,
        nfc: Cards::All,
        rfid: true,
        contact_key: true,
        wired: true,
        one_wire: true,
        bluetooth: true,
        computer: true,
    };

    /// Whether there is anything that an app could [keep sending](Drivers::keep_sending) with.
    pub(crate) const fn sends(&self) -> bool {
        !matches!(self, Self { air: false, nfc: Cards::Nothing | Cards::Ntag, rfid: false, contact_key: false, .. })
    }
}

/// The radios, the readers, the cable and the pins, as whoever has their drivers gives them to an app. The app names what
/// it wants as a value, and only what it may do, and what can be done at all, gets here.
///
/// Whether something else has the part is for whoever is here to know, and so are the limits of the place and of the time.
/// Whoever is here also ends what goes on when the person leaves it, as [`Nature`](oxiflipper_kit::Nature) says, and says
/// so with [`Guest::leaves`](crate::Guest::leaves). When this is dropped, all that the app did is over.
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
    /// An app that makes its signal meanwhile gives the pulses of it to [`Guest::pulses`](crate::Guest::pulses).
    fn air(&mut self, _ask: OnAir<'_>, _to: &mut Writer<'_>) -> impl Future<Output = Result<(), Refusal>> {
        async { Err(Refusal::NotPossible) }
    }

    /// Begins or ends something with cards of 13.56 MHz, or gives what the app has ready. It is never one of the three that
    /// have a call of their own here.
    fn nfc(&mut self, _ask: NfcRequest<'_>) -> impl Future<Output = Result<(), Refusal>> {
        async { Err(Refusal::NotPossible) }
    }

    /// [`NfcRequest::Exchange`].
    fn nfc_exchange(
        &mut self,
        _layer: Layer,
        _say: &[u8],
        _into: &mut [u8],
    ) -> impl Future<Output = Result<usize, Refusal>> {
        async { Err(Refusal::NotPossible) }
    }

    /// [`NfcRequest::Send`] and [`NfcRequest::Reset`]. The step is one that [is done](Came::is_done).
    fn nfc_step(&mut self, _step: Step<'_>, _into: &mut Frame) -> impl Future<Output = Result<Came, Refusal>> {
        async { Err(Refusal::NotPossible) }
    }

    /// The cards of 125 kHz. What `goes_on` is kept here, up to [`PULSES`](oxiflipper_kit::PULSES), and goes out with the
    /// last piece.
    fn rfid(&mut self, _ask: RfidUse<'_>) -> impl Future<Output = Result<(), Refusal>> {
        async { Err(Refusal::NotPossible) }
    }

    /// The keys that are held to a reader.
    fn contact_key(&mut self, _ask: KeyUse<'_>) -> impl Future<Output = Result<(), Refusal>> {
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

/// None of it is possible.
#[derive(Clone, Copy, Default, Debug)]
pub struct NoDrivers;

impl Drivers for NoDrivers {
    const CAN: Can = Can::NOTHING;
}
