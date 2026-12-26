// SPDX-License-Identifier: GPL-3.0-only

//! What the screens want done, and what comes of it, as values.

use oxiflipper_ui::Stays;
use oxiflipper_design::{Line, Text};
use oxiflipper_infrared::Message;
use oxiflipper_ports::bench::{
    Field, Holder, Level, LogLine, Look, Memory, Panel, Piece, Plug, Power, Refused, Register, Rgb, Sample, Stack,
    Subghz, Task, Wave,
};
use oxiflipper_protocol::oxi::Effect;
use oxiflipper_ui::Needs;

use crate::tune::Mistake;

/// The longest tune that a program can bring, in bytes.
pub(crate) const TUNE: usize = 256;

#[derive(Clone, PartialEq, Eq, Debug, Stays)]
pub struct Work {
    pub what: What,
    /// It ends by itself after so many milliseconds. What sends always has an end.
    pub longest: Option<u32>,
}

#[derive(Clone, PartialEq, Eq, Debug, Stays)]
#[allow(clippy::large_enum_variant, reason = "there is no heap to put the tune in")]
pub enum What {
    /// The first ones read, and read again until nobody wants it any more.
    Memory,
    Tasks,
    Log {
        after: u32,
        level: Level,
    },
    LogPins,
    Power,
    Registers,
    Cable,
    Stack,
    Pictures,
    /// Of one signal, which [`Held`](crate::Held) may still have.
    Timings(u32),
    /// The keys come to the screen. This only waits.
    Keys,
    Lamp(Lamp),
    /// The motor, with the green light.
    Shake,
    Play {
        tune: Melody,
        /// In percent.
        volume: u8,
    },
    Panel(Panel),
    Signals,
    Listen(Wave),
    Send(Wave),
    /// A carrier of Bluetooth on one channel after the other, with this power in decibels.
    Hop {
        channel: u8,
        power: u8,
    },
    /// 50 of them, on pin 2.
    Bursts,
    Field(Field),
    /// A smart card in its reader.
    Card,
    Usb(Plug),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Lamp {
    /// Each of these, a second each.
    Turns,
    Steady(Rgb),
    Blinks(Rgb),
    /// The light of the display as well.
    With(Rgb, u8),
    Off,
}

#[derive(Clone, PartialEq, Eq, Debug, Stays)]
#[allow(clippy::large_enum_variant, reason = "there is no heap to put the tune in")]
pub enum Melody {
    Test,
    /// In hertz and milliseconds.
    Tone(u16, u32),
    File(Line),
    Text(Text<TUNE>),
}

impl oxiflipper_ui::Work for Work {
    fn effect(&self) -> Effect {
        match self.what {
            What::Memory
            | What::Tasks
            | What::Log { .. }
            | What::LogPins
            | What::Power
            | What::Registers
            | What::Cable
            | What::Stack
            | What::Pictures
            | What::Timings(_) => Effect::Reads,
            // A light, a sound and the contrast leave nothing behind.
            What::Keys
            | What::Lamp(_)
            | What::Shake
            | What::Play { .. }
            | What::Panel(_)
            | What::Signals
            | What::Listen(_) => Effect::Listens,
            What::Usb(_) => Effect::Changes,
            What::Send(_) | What::Hop { .. } | What::Bursts | What::Field(_) | What::Card => Effect::Sends,
        }
    }

    fn needs(&self) -> Needs {
        match self.what {
            What::Signals | What::Bursts => Needs::INFRARED,
            What::Listen(wave) | What::Send(wave) => match wave {
                Wave::Subghz { radio: Subghz::Inside(_), .. } => Needs::SUBGHZ,
                Wave::Subghz { radio: Subghz::Outside, .. } => Needs::SUBGHZ_OUTSIDE,
                Wave::Bluetooth { .. } => Needs::NOTHING,
            },
            What::Field(Field::Rfid { .. }) => Needs::RFID,
            What::Field(Field::Nfc) => Needs::NFC,
            What::Play { .. } => Needs::SPEAKER,
            What::Memory | What::Tasks | What::Log { .. } | What::LogPins | What::Power | What::Registers => {
                Needs::NOTHING
            }
            What::Cable | What::Stack | What::Pictures | What::Timings(_) | What::Keys | What::Lamp(_) => {
                Needs::NOTHING
            }
            What::Shake | What::Panel(_) | What::Hop { .. } | What::Card | What::Usb(_) => Needs::NOTHING,
        }
    }

    fn name(&self) -> &'static str {
        match self.what {
            What::Memory => "memory.read",
            What::Tasks => "tasks.read",
            What::Log { .. } | What::LogPins => "log.read",
            What::Power | What::Registers => "registers.read",
            What::Cable => "usb.look",
            What::Stack => "bluetooth.look",
            What::Pictures | What::Panel(_) => "display.test",
            What::Timings(_) => "infrared.timings",
            What::Keys => "keys.follow",
            What::Lamp(_) => "light.set",
            What::Shake => "vibration.set",
            What::Play { .. } => "sound.play",
            What::Signals => "infrared.listen",
            What::Listen(_) => "radio.listen",
            What::Send(_) | What::Hop { .. } => "radio.send",
            What::Bursts => "infrared.test",
            What::Field(_) => "field.set",
            What::Card => "card.follow",
            What::Usb(_) => "usb.set",
        }
    }
}

#[derive(Clone, PartialEq, Eq, Debug, Stays)]
pub enum Found {
    Memory(Memory),
    Piece(usize, Piece),
    Task(usize, Task),
    /// All of them were told: how many there are, and how much of the last second nothing ran.
    Tasks {
        count: usize,
        idle: u16,
    },
    Line(LogLine),
    LogPins(Option<Holder>),
    Power(Power),
    Register(usize, Register),
    Cable(Look),
    Stack(Stack, Option<Holder>),
    /// In the last second.
    Pictures(u32),
    /// A tune cannot be read. Nothing of it was played.
    Mistake(Mistake),
    /// A signal with a number of its own.
    Signal(u32, Heard),
    /// The one before came again.
    Again,
    /// The next piece of the timings, as a text. There may be more.
    Timings(Text<64>),
    /// The timings had to go.
    NotKept,
    /// What the radio is really tuned to, in kilohertz.
    Tuned(u32),
    Sample(Sample),
    Refused(Refused),
    /// How long the bursts really took, in microseconds.
    Took(u32),
    Exchange(Exchange),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Heard {
    Known(Message),
    /// Of no known protocol: how many timings, and a number made from them.
    Unknown {
        count: u16,
        mark: u16,
    },
    TooLong,
    Lost,
}

/// What the computer asked of the smart card, and its answer.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub struct Exchange {
    pub command: Bytes,
    pub data: Bytes,
    /// The end of the answer, which says how it went.
    pub status: [u8; 2],
}

/// The start of some bytes, and how many there were.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub struct Bytes {
    start: [u8; Self::KEPT],
    count: u16,
}

impl Bytes {
    pub const KEPT: usize = 24;

    pub fn of(bytes: &[u8], count: usize) -> Self {
        let mut start = [0; Self::KEPT];
        start.iter_mut().zip(bytes).for_each(|(kept, byte)| *kept = *byte);
        Self { start, count: u16::try_from(count).unwrap_or(u16::MAX) }
    }

    pub fn kept(&self) -> &[u8] {
        &self.start[..usize::from(self.count).min(Self::KEPT)]
    }

    pub fn is_whole(&self) -> bool {
        usize::from(self.count) <= Self::KEPT
    }
}
