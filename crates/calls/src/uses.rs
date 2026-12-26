// SPDX-License-Identifier: GPL-3.0-only

//! What an app does with the radios, the readers and the pins, as it crosses.

use oxiflipper_kit::{
    Ban, By, ContactKey, KeyRole, Lasts, Missing, Part, Pin, Refusal, Right, Trouble, Which, WireTalk,
    ibutton::{Command, Speed},
    rfid::{
        Card, Demodulation, Protocol, em4305,
        t5577::{self, Block, Page},
    },
    signal::{Carrier, Level, Pulse},
};

use crate::{
    many::Many,
    wire::{Bad, Crosses, Reader, Writer, crosses_as, crosses_whole},
};

/// How many pulses go into one message at most, on the way in and on the way out.
pub const TRAIN: usize = 128;

/// One call of [`Hardware`](oxiflipper_kit::Hardware). A part that is not here does not cross yet, and is not there for an
/// app of the card.
///
/// The answer has the [`Refusal`], if there is one, and what else the call gives. Where a use says that so many pulses
/// come, they are in [`Request::Pulses`](crate::Request::Pulses) after it, at most [`TRAIN`] in each. The app sends no more
/// of them once it was refused, and what is said to the last one is the answer to all of it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Use<'a> {
    Stop(Part),
    KeepSending(Part),
    Rfid(RfidUse<'a>),
    ContactKey(KeyUse<'a>),
    /// Besides the refusal the answer has a [`WireAnswer`], and then the bytes that were read.
    OneWire(WireUse<'a>),
}

/// Each is a method of [`Rfid`](oxiflipper_kit::Rfid).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RfidUse<'a> {
    Read,
    Be(Card),
    Write(Card),
    WriteT5577 { image: t5577::Image, old: t5577::Password, new: t5577::Password },
    WatchField,
    HoldField(u32),
    SendPulses { count: u16, lasts: Lasts },
    ReadOnly(Demodulation),
    Record { file: &'a str, field: Carrier },
    Play { file: &'a str, lasts: Lasts },
    Listen(Carrier),
    Ask { field: Carrier, count: u16 },
    BePulses { count: u16, lasts: Lasts },
    WriteEm4305(em4305::Image),
    WriteBlocks { blocks: Many<'a, Block>, password: t5577::Password },
    LockBlock { block: Block, password: t5577::Password },
}

impl RfidUse<'_> {
    /// How many pulses come after it.
    pub const fn pulses(&self) -> usize {
        match self {
            Self::SendPulses { count, .. } | Self::Ask { count, .. } | Self::BePulses { count, .. } => *count as usize,
            _ => 0,
        }
    }
}

/// Each is a method of [`ContactKeys`](oxiflipper_kit::ContactKeys).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum KeyUse<'a> {
    Read,
    Save(&'a str),
    Be(KeyRole<'a>),
    Write(KeyRole<'a>),
}

/// Each is one or two methods of [`OneWire`](oxiflipper_kit::OneWire).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum WireUse<'a> {
    Open(Pin),
    /// Writes this, and then reads so many bytes, which are at most [`WireUse::PIECE`]. What is longer takes several of
    /// them, and only the first has a reset.
    Talk {
        how: WireTalk,
        write: &'a [u8],
        read: u16,
    },
    Bit {
        bit: bool,
        speed: Speed,
    },
    Next {
        which: Which,
        after: Option<[u8; 8]>,
    },
    Be {
        pin: Pin,
        number: [u8; 8],
        knows_overdrive: bool,
        commands: Many<'a, Command<'a>>,
    },
    Answer {
        code: u8,
        says: &'a [u8],
    },
}

impl WireUse<'_> {
    /// How many bytes go one way in one message.
    pub const PIECE: usize = 512;
}

/// What a [`WireUse`] gives besides bytes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum WireAnswer {
    Done,
    Bit(bool),
    Chip(Option<[u8; 8]>),
}

crosses_as!(Use<'a> {
    0 => Stop(part),
    1 => KeepSending(part),
    2 => Rfid(work),
    3 => ContactKey(work),
    4 => OneWire(work),
});

crosses_as!(RfidUse<'a> {
    0 => Read,
    1 => Be(card),
    2 => Write(card),
    3 => WriteT5577 { image, old, new },
    4 => WatchField,
    5 => HoldField(frequency),
    6 => SendPulses { count, lasts },
    7 => ReadOnly(how),
    8 => Record { file, field },
    9 => Play { file, lasts },
    10 => Listen(field),
    11 => Ask { field, count },
    12 => BePulses { count, lasts },
    13 => WriteEm4305(image),
    14 => WriteBlocks { blocks, password },
    15 => LockBlock { block, password },
});

crosses_as!(KeyUse<'a> { 0 => Read, 1 => Save(file), 2 => Be(role), 3 => Write(role) });

crosses_as!(WireUse<'a> {
    0 => Open(pin),
    1 => Talk { how, write, read },
    2 => Bit { bit, speed },
    3 => Next { which, after },
    4 => Be { pin, number, knows_overdrive, commands },
    5 => Answer { code, says },
});

crosses_as!(WireAnswer { 0 => Done, 1 => Bit(bit), 2 => Chip(number) });

crosses_as!(Part {
    0 => Infrared,
    1 => SubGhz,
    2 => Nfc,
    3 => Rfid,
    4 => ContactKey,
    5 => Usb,
    6 => Bluetooth,
    7 => Pins,
    8 => I2c,
    9 => Spi,
    10 => Serial,
    11 => OneWire,
    12 => Power,
    13 => Terminal,
});

crosses_as!(Refusal {
    0 => InUse(by),
    1 => Missing(what),
    2 => NotAllowed(ban),
    3 => NotPossible,
    4 => Damaged,
    5 => Overloaded,
    6 => File(trouble),
});

crosses_as!(By { 0 => App(part), 1 => Module, 2 => Other });

crosses_as!(Missing { 0 => Radio, 1 => Card, 2 => Computer, 3 => Chip, 4 => File });

crosses_as!(Ban { 0 => Right(right), 1 => Key, 2 => Person, 3 => Region, 4 => Locked });

crosses_as!(Right {
    0 => Keyboard,
    1 => AllFiles,
    2 => Write,
    3 => Pins,
    4 => Radio,
    5 => Card,
    6 => Internet,
    7 => Accessory,
    8 => Terminal,
});

crosses_as!(Lasts { 0 => Once, 1 => Times(times), 2 => WhileHeld, 3 => UntilStopped });

crosses_as!(Pin {
    0 => A7,
    1 => A6,
    2 => A4,
    3 => B3,
    4 => B2,
    5 => C3,
    6 => Swc,
    7 => Sio,
    8 => Tx,
    9 => Rx,
    10 => C1,
    11 => C0,
    12 => W1,
});

crosses_as!(Speed { 0 => Regular, 1 => Overdrive, 2 => Tm01x });

crosses_as!(Which { 0 => All, 1 => Family(family), 2 => Alarmed });

crosses_whole!(WireTalk { speed, has_reset, pause });

crosses_whole!(Command<'a> { code, takes, says, is_addressed });

crosses_as!(ContactKey { 0 => Dallas(number), 1 => Cyfral(number), 2 => Metakom(number) });

crosses_as!(KeyRole<'a> { 0 => Key(key), 1 => File(file) });

crosses_as!(Demodulation { 0 => Ask, 1 => Psk });

crosses_as!(Page { 0 => First, 1 => Second });

crosses_whole!(Block { page, at, data });

crosses_whole!(Carrier { frequency, duty });

impl Crosses<'_> for [u8; 8] {
    fn write(&self, to: &mut Writer<'_>) {
        to.raw(self);
    }

    fn read(from: &mut Reader<'_>) -> Result<Self, Bad> {
        from.raw(8)?.try_into().map_err(|_| Bad)
    }
}

const HIGH: u32 = 1 << 31;

impl Crosses<'_> for Pulse {
    fn write(&self, to: &mut Writer<'_>) {
        to.put(self.length() | if self.level() == Level::High { HIGH } else { 0 });
    }

    fn read(from: &mut Reader<'_>) -> Result<Self, Bad> {
        let bits = from.take::<u32>()?;
        Ok(Self::new(if bits & HIGH == 0 { Level::Low } else { Level::High }, bits & !HIGH))
    }
}

/// Under the name that it has in a file, which never changes.
impl<'a> Crosses<'a> for Card {
    fn write(&self, to: &mut Writer<'_>) {
        to.put(self.protocol().name());
        to.put(self.data());
    }

    fn read(from: &mut Reader<'a>) -> Result<Self, Bad> {
        let protocol = Protocol::named(from.take()?).ok_or(Bad)?;
        Self::new(protocol, from.take()?).ok_or(Bad)
    }
}

/// Neither chip has more of them.
const WORDS: usize = 9;

impl<'a> Crosses<'a> for t5577::Image {
    fn write(&self, to: &mut Writer<'_>) {
        to.put(Many::new(self.blocks()));
    }

    fn read(from: &mut Reader<'a>) -> Result<Self, Bad> {
        let mut blocks = [0; WORDS];
        let blocks = from.take::<Many<'_, u32>>()?.collect(&mut blocks).ok_or(Bad)?;
        Self::of_blocks(blocks).ok_or(Bad)
    }
}

impl<'a> Crosses<'a> for em4305::Image {
    fn write(&self, to: &mut Writer<'_>) {
        // The one that says how to send is the last.
        let mut words = [0; WORDS + 1];
        let count = words.iter_mut().zip(self.words()).map(|(place, (_, word))| *place = word).count();
        to.put(Many::new(&words[..count]));
    }

    fn read(from: &mut Reader<'a>) -> Result<Self, Bad> {
        let mut words = [0; WORDS + 1];
        let words = from.take::<Many<'_, u32>>()?.collect(&mut words).ok_or(Bad)?;
        let (config, data) = words.split_last().ok_or(Bad)?;
        Self::of_words(*config, data).ok_or(Bad)
    }
}

/// What the firmware says first to a [`Use`].
pub fn put_refusal(to: &mut Writer<'_>, refusal: Option<Refusal>) {
    crate::put_reply(to, Ok(()));
    to.put(refusal);
}

/// Why it could not even be asked.
pub(crate) const fn unasked(trouble: Trouble) -> Refusal {
    match trouble {
        Trouble::Damaged => Refusal::Damaged,
        trouble => Refusal::File(trouble),
    }
}
