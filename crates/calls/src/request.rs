// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_kit::{Block, Crypt, Deed, Entry, Fact, Glow, LogLevel, NoKey, Over, Part, Rgb, Space, Trouble};

use crate::{
    device::Beats,
    hardware::Rest,
    sound::Tune,
    wire::{Bad, Crosses, Reader, Writer, crosses_as, crosses_whole},
};

/// What an app asks for while it works, and waits for. A name is as [`Files`](oxiflipper_kit::Files) has it. A new area
/// brings a new case, and [`VERSION`](crate::VERSION) goes up with it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Request<'a> {
    /// What is in a folder, from this [`place`](Entry::place) on. The answer has where the list goes on, or
    /// [`NO_MORE`], and then [`entries`].
    List {
        folder: &'a str,
        from: u32,
    },
    /// The bytes from here on, and at most so many. None is the end.
    Read {
        name: &'a str,
        from: u32,
        most: u16,
    },
    /// Begins to save. Only [`Request::Piece`] and [`Request::Keep`] may come after it, until it is kept or there is a
    /// trouble.
    Save {
        name: &'a str,
        over: Over,
    },
    Piece(&'a [u8]),
    /// That was all of it.
    Keep,
    /// Writes over what is there. The answer has how many of the bytes that was, as a `u16`.
    Write {
        name: &'a str,
        at: u32,
        bytes: &'a [u8],
    },
    /// Puts this at the end of a file, or makes the file.
    Add {
        name: &'a str,
        bytes: &'a [u8],
    },
    /// Puts a part of another file at the end of this one. The answer has how much that was, as a `u16`.
    AddFrom {
        name: &'a str,
        from: &'a str,
        at: u32,
        most: u16,
    },
    /// Does a part of making a file longer, with zeros, up to this size. The answer has how long it is now, as a `u32`.
    Lengthen {
        name: &'a str,
        size: u32,
    },
    /// Takes away what a file has after this size.
    Shorten {
        name: &'a str,
        size: u32,
    },
    Replace {
        name: &'a str,
        to: &'a str,
    },
    Rename {
        name: &'a str,
        to: &'a str,
    },
    Delete {
        name: &'a str,
    },
    /// The answer has the size, as a `u32`.
    Size {
        name: &'a str,
    },
    /// The answer has a [`Space`].
    Space,
    /// Fine for one that is there.
    MakeFolder {
        name: &'a str,
    },
    /// These notes in the place of what is heard now. The answer has how many were taken, as a `u8`.
    Play(Tune<'a>),
    /// The same, after what is there already.
    PlayNext(Tune<'a>),
    /// The answer says whether it plays. Then the app gets [`Event::Samples`](crate::Event::Samples) again and again.
    Stream {
        rate: u32,
    },
    /// The answer has a `bool`, which says nothing.
    Silence,
    /// This one and the five after it are the calls of [`Device`](oxiflipper_kit::Device). The answer has nothing where
    /// nothing is said here.
    Light(Option<Glow>),
    Blink {
        color: Rgb,
        milliseconds: u16,
    },
    /// The answer has how many were taken, as a `u8`.
    Vibrate(Beats),
    /// In percent of what the person chose.
    Backlight(Option<u8>),
    /// The answer has at most this many, or none when the chip does not give them.
    RandomBytes {
        most: u16,
    },
    Tell(Deed),
    /// The answer has a text, or none.
    Fact(Fact),
    /// The answer has the [`BatteryDetails`](oxiflipper_kit::BatteryDetails), or none.
    BatteryDetails,
    /// The answer has the [`Modules`](oxiflipper_kit::Modules).
    Modules,
    /// The answer has the time in microseconds, as a `u32` that goes round.
    Micros,
    /// The answer has nothing.
    Log {
        level: LogLevel,
        text: &'a str,
    },
    /// The answer has the last level that gets into the log, or none.
    LogLevel,
    /// The answer has the key, or [`NoKey`].
    OwnKey,
    /// The answer has the blocks after it, or [`NoKey`].
    UseSlot {
        slot: u8,
        crypt: Crypt,
        start: Block,
        /// Of whole ones, [`BLOCKS`] at the most.
        blocks: &'a [u8],
    },
    /// Ends all that the app does with this part of the hardware. This one and those after it are answered with
    /// [`put_answer`](crate::put_answer).
    Stop(Part),
    /// See [`Hardware::keep_sending`](oxiflipper_kit::Hardware::keep_sending).
    KeepSending(Part),
    /// It has an [`OnAir`](crate::OnAir).
    OnAir(Rest<'a>),
    /// It has an [`NfcRequest`](crate::NfcRequest).
    Nfc(Rest<'a>),
    /// It has an [`RfidUse`](crate::RfidUse).
    Rfid(Rest<'a>),
    /// It has a [`KeyUse`](crate::KeyUse).
    ContactKey(Rest<'a>),
    /// It has a [`WireUse`](crate::WireUse).
    OneWire(Rest<'a>),
    /// It has a [`Wired`](crate::Wired).
    Wired(Rest<'a>),
    /// It has an [`OnBluetooth`](crate::OnBluetooth).
    Bluetooth(Rest<'a>),
    /// It has a [`Computer`](crate::Computer).
    Computer(Rest<'a>),
}

/// How many blocks one [`Request::UseSlot`] has at the most.
pub const BLOCKS: usize = 16;

/// How the answer to each of them starts, but for those of the hardware.
pub type Reply = Result<(), Trouble>;

crosses_as!(Request<'a> {
    0 => List { folder, from },
    1 => Read { name, from, most },
    2 => Save { name, over },
    3 => Piece(bytes),
    4 => Keep,
    5 => Write { name, at, bytes },
    6 => Add { name, bytes },
    7 => AddFrom { name, from, at, most },
    8 => Lengthen { name, size },
    9 => Shorten { name, size },
    10 => Replace { name, to },
    11 => Rename { name, to },
    12 => Delete { name },
    13 => Size { name },
    14 => Space,
    15 => MakeFolder { name },
    16 => Play(tune),
    17 => PlayNext(tune),
    18 => Stream { rate },
    19 => Silence,
    20 => Light(glow),
    21 => Blink { color, milliseconds },
    22 => Vibrate(beats),
    23 => Backlight(percent),
    24 => RandomBytes { most },
    25 => Tell(deed),
    26 => Fact(fact),
    27 => BatteryDetails,
    28 => Modules,
    29 => Micros,
    30 => Log { level, text },
    31 => LogLevel,
    32 => OwnKey,
    33 => UseSlot { slot, crypt, start, blocks },
    34 => Stop(part),
    35 => KeepSending(part),
    36 => OnAir(ask),
    37 => Nfc(ask),
    38 => Rfid(ask),
    39 => ContactKey(ask),
    40 => OneWire(ask),
    41 => Wired(ask),
    42 => Bluetooth(ask),
    43 => Computer(ask),
});

crosses_whole!(Space { total, free });

crosses_as!(Over { 0 => Nothing, 1 => Itself });

crosses_as!(Trouble {
    0 => NoCard,
    1 => Full,
    2 => Taken,
    3 => Gone,
    4 => Protected,
    5 => BadName,
    6 => Damaged,
    7 => NotAllowed,
    8 => InUse,
});

crosses_as!(Crypt { 0 => Encrypt, 1 => Decrypt });

crosses_as!(NoKey { 0 => Empty, 1 => Silent });

crosses_whole!(Entry<'a> { name, is_folder, size, changed, place });

/// Where a list goes on that is over.
pub const NO_MORE: u32 = u32::MAX;

pub fn put_reply(to: &mut Writer<'_>, reply: Reply) {
    to.put(reply.err());
}

pub fn read_reply(from: &mut Reader<'_>) -> Result<Reply, Bad> {
    Ok(from.take::<Option<Trouble>>()?.map_or(Ok(()), Err))
}

/// Whether there was room for it.
pub fn put_entry(to: &mut Writer<'_>, entry: Entry<'_>) -> bool {
    to.try_to(|to| entry.write(to))
}

/// What a [`Request::List`] found, after its reply and the number that says where it goes on.
pub fn entries<'a>(from: &mut Reader<'a>) -> impl Iterator<Item = Result<Entry<'a>, Bad>> {
    core::iter::from_fn(|| (!from.rest().is_empty()).then(|| from.take()))
}
