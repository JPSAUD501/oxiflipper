// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_signal::{Level, Pulse};

use crate::{
    ContactKey, Flaw, Led, NfcCard, OnBus, Part, Pin, Refusal, Request, SerialSettings, ccid,
    hid::Lamps,
    infrared::Signal,
    nfc, rfid,
    subghz::{Code, Quality, Strength},
    terminal::Pressed,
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
    /// How far something is that has an end, from 0 to 100: a write, or the reading of a card.
    Progress(Part, u8),
    /// A button of a remote. While it stays down the same one comes again and again.
    Infrared(Signal<'a>),
    /// Marks and pauses as they came, in pieces, from [`Part::Infrared`] or [`Part::SubGhz`]. A mark is high.
    Pulses(Part, &'a [Pulse]),
    /// Nothing came for as long as the app asked to wait for the end of a signal, so what came is whole. It is told once,
    /// and the pause itself comes with the next pulses.
    Silence(Part),
    /// A code from [`Part::SubGhz`], and how loud it was. While a remote is held the same one comes again and again.
    Code(&'a Code, Strength),
    /// What was in a packet, how loud it was, and how well it could be read. One that came damaged is not here.
    Packet(&'a [u8], Strength, Quality),
    /// A card of 13.56 MHz is there.
    Card(NfcCard),
    /// The card, or the key, is not there any more.
    Gone(Part),
    /// What a reader asks the card that the device is, in at most [`LONGEST_COMMAND`](crate::LONGEST_COMMAND) bytes.
    Asked(&'a [u8]),
    /// The field of a reader is there, on this many Hz, or it is not any more: [`Part::Nfc`] or [`Part::Rfid`]. It comes
    /// again when the frequency is another. An app that answers a reader hears of it too.
    Field(Part, Option<u32>),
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
    /// Some bytes, or pulses, were lost here, or came damaged, on this channel. For a pin that is its number, and for a
    /// radio 0. What came damaged on a serial port is a [`News::Flawed`].
    Broken(Part, u8),
    /// After the last bytes nothing came for as long as two of them take, so what came is whole. Only
    /// [`Part::Serial`] says it.
    Pause(u8),
    /// What a computer set one of the ports of [`UsbRole::Serial`](crate::UsbRole::Serial) to, for an app that is the bridge
    /// to a real one.
    Port {
        channel: u8,
        settings: SerialSettings,
        /// DTR: on most computers, whether a program has it open.
        is_open: bool,
        /// RTS. With DTR it resets many boards.
        is_asking: bool,
    },
    /// How many bytes a computer read from the disk that the device is, and wrote to it, since it began.
    Disk {
        read: u64,
        written: u64,
    },
    /// What a computer asks the device of [`UsbRole::Class`](crate::UsbRole::Class), with what it sent along.
    Request(Request, &'a [u8]),
    /// A pin changed to this, at this moment, in microseconds of a clock that goes round.
    Pin(Pin, Level, u32),
    PinPulses(Pin, &'a [Pulse]),
    /// See [`News::Silence`].
    PinSilence(Pin),
    /// All of [`Pins::pulses`](crate::Pins::pulses) or [`Pins::bits`](crate::Pins::bits) went out.
    PulsesOver(Pin),
    /// In millivolts, one pin after the other as the app gave them.
    Samples(&'a [u16]),
    /// What others say on the bus of [`I2c::overhear`](crate::I2c::overhear), in pieces.
    OnBus(&'a [OnBus]),
    /// What a person typed in the terminal after the name.
    Command(&'a str),
    /// The last bit of all that the app wrote on this channel is out, and there is room again. Only [`Part::Serial`] says
    /// it.
    Sent(Part, u8),
    /// A byte came damaged on this channel of [`Part::Serial`], and is not among the others. One that was lost is a
    /// [`News::Broken`].
    Flawed(u8, Flaw),
    /// A card of 13.56 MHz of which not all could be read. What was read is kept, and [`Nfc::save`](crate::Nfc::save) puts
    /// it in a file. With no trouble the reading came to its end, and the card keeps the rest to itself.
    ReadInPart(NfcCard, Option<nfc::Trouble>),
    /// A reader chose the card that the device is, and talks to it now. When it is gone, [`News::Field`] says so.
    Chosen,
    /// What a reader said to the card of [`Role::Frames`](crate::Role::Frames), just as it came, and after the answer that
    /// was prepared for it. What sends the card to sleep comes too.
    Frame(&'a nfc::Frame),
    /// How one try went to write to a blank, of [`Part::Rfid`] or [`Part::ContactKey`]. The firmware goes on trying, and
    /// [`News::Ended`] says when it is right.
    Tried(Part, Try),
    /// A reader took the number of the key that the device is, for [`Part::ContactKey`]. Whether it lets the person in, it
    /// keeps to itself.
    Served(Part),
    /// A master gave this command to the chip of [`OneWire::be`](crate::OneWire::be), with the bytes that came after it.
    /// They are fewer than the command takes when the master stopped before.
    Told(u8, &'a [u8]),
    /// The answer to the last [`News::Command`] is over before the app was done: the person pressed Ctrl+C, the computer is
    /// gone, or the device was locked. The app stops what it did for it.
    Interrupted,
    /// A key in the terminal, after [`Terminal::take_keys`](crate::Terminal::take_keys).
    Key(Pressed),
    /// A letter that a person typed on a computer that controls the device. While a keyboard of the firmware is on the
    /// screen the letter goes there. Enter, Escape and the arrows are never here: they are the keys of the device. It
    /// takes no right, and comes only while the app is on the screen.
    Typed(char),
    /// Whether the computer at the other end sleeps, from [`Part::Usb`] or [`Part::Bluetooth`]. It is still connected. A
    /// keyboard that presses something wakes it, when the computer lets it.
    Asleep(Part, bool),
    /// There is room again on this channel, after a call that did not take all: [`Part::Usb`], [`Part::Bluetooth`],
    /// [`Part::Serial`], [`Part::Terminal`] or [`Part::Session`]. The last two have only channel 0.
    Room(Part, u8),
    /// The computer turned on the card of [`UsbRole::SmartCard`](crate::UsbRole::SmartCard), or started it over. What was
    /// open or allowed on it is not any more.
    CardOn,
    /// What the computer asks that card, whole. [`Usb::answer_card`](crate::Usb::answer_card) is the answer. The computer
    /// waits, and asks nothing else until then.
    CardAsked(ccid::Command<'a>),
    /// What the program wants that leads the app. [`Leader::answer`](crate::Leader::answer) says how it went.
    Led(Led<'a>),
    /// Something for the program is there to [`take`](crate::Session::take).
    Waiting,
}

/// What came of one try to write to a blank.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Try {
    /// Nothing is there that answers.
    Nothing,
    /// Something answers, and it is not what it should become. A key with a memory is left as it is then.
    Other,
    /// It is there, and does not take it: it may be locked, or no blank.
    Refused,
    /// It was taken away before the end, so it has only a part.
    Part,
    /// It takes longer than it does with a good blank, so maybe it is held to the wrong place.
    Slow,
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
