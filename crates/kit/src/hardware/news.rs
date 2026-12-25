// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_signal::{Level, Pulse};

use crate::{
    ContactKey, NfcCard, Part, Pin, Refusal, Request,
    hid::Lamps,
    infrared::Signal,
    rfid,
    subghz::{Code, Strength},
};

/// What came of the hardware that the app uses, for [`App::news`](crate::App::news). An app takes what it asked for, and
/// all other news are nothing to it, so there can be more of them later.
#[derive(Clone, Copy, PartialEq, Debug)]
#[non_exhaustive]
pub enum News<'a> {
    /// What a key began with this part is over: a signal, a card that the device was, a pin that it drove. What the app
    /// listens to goes on. It does not come for what the app stopped itself.
    Ended(Part, Ending),
    /// The part itself is gone, and all that the app did with it: the radio on top was pulled out.
    Lost(Part, Refusal),
    /// How far something is that has an end, from 0 to 100.
    Progress(Part, u8),
    /// A button of a remote. While it stays down the same one comes again and again.
    Infrared(Signal<'a>),
    /// Marks and pauses as they came, in pieces, from [`Part::Infrared`] or [`Part::SubGhz`]. A mark is high.
    Pulses(Part, &'a [Pulse]),
    /// A code from [`Part::SubGhz`], and how loud it was. While a remote is held the same one comes again and again.
    Code(&'a Code, Strength),
    /// What was in a packet, and how loud it was. One that came damaged is not here.
    Packet(&'a [u8], Strength),
    /// A card of 13.56 MHz is there.
    Card(NfcCard),
    /// The card, or the key, is not there any more.
    Gone(Part),
    /// What a reader asks the card that the device is.
    Asked(&'a [u8]),
    /// Whether the field of a reader is there: [`Part::Nfc`] or [`Part::Rfid`].
    Field(Part, bool),
    /// A card of 125 kHz.
    Tag(&'a rfid::Card),
    ContactKey(ContactKey),
    /// Whether something is at the other end of [`Part::Usb`] or [`Part::Bluetooth`].
    Connected(Part, bool),
    /// The lamps that the computer turned on, on the keyboard that the device is.
    Lamps(Lamps),
    /// Bytes from [`Part::Usb`], [`Part::Bluetooth`] or [`Part::Serial`], in the order in which they came. Each part says
    /// what its channels are.
    Bytes(Part, u8, &'a [u8]),
    /// Some bytes were lost here, or came damaged, on this channel.
    Broken(Part, u8),
    /// After the last bytes nothing came for as long as two of them take, so what came is whole. Only
    /// [`Part::Serial`] says it.
    Pause(u8),
    /// What a computer asks the device of [`UsbRole::Class`](crate::UsbRole::Class), with what it sent along.
    Request(Request, &'a [u8]),
    /// A pin changed to this, at this moment, in microseconds of a clock that goes round.
    Pin(Pin, Level, u32),
    PinPulses(Pin, &'a [Pulse]),
    /// All of [`Pins::pulses`](crate::Pins::pulses) or [`Pins::bits`](crate::Pins::bits) went out.
    PulsesOver(Pin),
    /// In millivolts, one pin after the other as the app gave them.
    Samples(&'a [u16]),
    /// What a person typed in the terminal after the name.
    Command(&'a str),
}

/// Why something is over.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Ending {
    /// All of it was done, or the key that it was for came up.
    Whole,
    /// The person went back, opened the panel, or locked the device.
    Stopped,
    /// It did not work, or not to its end.
    Refused(Refusal),
}
