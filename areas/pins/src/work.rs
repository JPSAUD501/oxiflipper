// SPDX-License-Identifier: GPL-3.0-only

//! What the screens want done with the header, and what they hear of it, as values.

use oxiflipper_design::{Line, Text};
pub use oxiflipper_ports::{
    Bridge, Broken, Computer, Fault, Holder, Passed, Pin, PinSet, Pull, SerialLine, Supply, Taken, Use,
};
use oxiflipper_protocol::oxi::Effect;
use oxiflipper_ui::options::{Rgb, Value};

use crate::{door::Code, options::TvColor, sfp::Module};

/// One thing to do, and whether what has the pins or the cable makes room for it. Only the person says that, on a
/// question that names it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Work {
    pub does: Does,
    pub takes_over: bool,
    pub until: Until,
}

/// When something that would go on is over.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Until {
    /// When nobody wants it any more.
    #[default]
    Stopped,
    /// With the first thing that it finds.
    Once,
    /// After so many milliseconds.
    After(u32),
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Does {
    /// What each pin does, and 5 V.
    Look,
    Power {
        is_on: bool,
    },
    Drive(Drive),
    /// The adapter from serial to USB.
    Bridge(Bridge),
    /// Listens to a serial output.
    Hear {
        line: SerialLine,
        /// Each byte goes back to where it came from.
        echoes: bool,
    },
    /// Asks each address whether a chip is there.
    FindChips,
    /// The registers of the chip, which stay in [`Held`](crate::Held) once all of them are there.
    ReadChip(ChipPart),
    /// Only a program asks for this.
    WriteChip {
        address: u8,
        at: Register,
        bytes: Few,
    },
    /// The module that is there stays in [`Held`](crate::Held).
    FindSfp,
    /// Listens to a reader of doors, by both kinds of wiring at once.
    HearDoor {
        /// 5 V is on for the reader until this is over.
        gives_power: bool,
    },
    /// Whether an expansion module is connected.
    LookForModules,
    /// Finds the name that is free, from the one that is wanted.
    FreeName {
        wanted: Line,
    },
    /// Writes a new file. One that is there already stays, and the work ends with `Exists`.
    Save {
        name: Line,
        keep: Keep,
    },
}

/// What every pin that is not free does. It holds for as long as the work goes on, and then each is free again.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Drive {
    /// Sets of [`Pin::bit`].
    pub high: PinSet,
    pub low: PinSet,
    pub wave: Option<Wave>,
    pub reads: Option<Input>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Wave {
    pub pin: Pin,
    pub hertz: u32,
    /// How much of the time it is high, in percent.
    pub pulse: u8,
}

/// The pin of a hole, when nothing in the device uses it. To drive one of the others can break the device, and no screen
/// here warns of that.
pub(crate) fn free_pin(number: u32) -> Option<Pin> {
    Pin::numbered(number).filter(|pin| !pin.is_reserved())
}

/// A pin that is only read.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Input {
    pub pin: Pin,
    pub pull: Pull,
}

impl Drive {
    pub const fn is_driving(&self) -> bool {
        self.high | self.low != 0 || self.wave.is_some()
    }
}

/// Some registers of a chip.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ChipPart {
    pub address: u8,
    pub from: Register,
    /// From 1 to 256.
    pub count: u16,
}

impl ChipPart {
    pub(crate) const fn first(address: u8) -> Self {
        Self { address, from: Register::Byte(0), count: 256 }
    }
}

/// The number of a register, as its chip takes it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Register {
    /// The chip has none, or goes on from where it is.
    None,
    Byte(u8),
    Word(u16),
}

impl Register {
    /// Puts it at the start of what is sent, and says how long it is.
    pub(crate) fn write(self, into: &mut [u8]) -> usize {
        let ([high, low], count) = match self {
            Self::None => ([0; 2], 0),
            Self::Byte(byte) => ([byte, 0], 1),
            Self::Word(word) => (word.to_be_bytes(), 2),
        };
        into.iter_mut().zip([high, low]).take(count).map(|(place, byte)| *place = byte).count()
    }

    pub(crate) const fn after(self, many: u16) -> Self {
        match self {
            Self::None => Self::None,
            Self::Byte(byte) => Self::Byte(byte.wrapping_add(many as u8)),
            Self::Word(word) => Self::Word(word.wrapping_add(many)),
        }
    }
}

/// What a person saves.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Keep {
    /// The registers that are in [`Held`](crate::Held).
    Chip {
        address: u8,
    },
    /// The module that is in [`Held`](crate::Held).
    Module,
    Code(Code),
}

impl oxiflipper_ui::Work for Work {
    fn effect(&self) -> Effect {
        match &self.does {
            Does::Look | Does::LookForModules | Does::FreeName { .. } => Effect::Reads,
            Does::FindChips | Does::ReadChip(_) | Does::FindSfp => Effect::Listens,
            Does::Drive(drive) if !drive.is_driving() => Effect::Listens,
            Does::Hear { echoes: false, .. } | Does::HearDoor { gives_power: false } => Effect::Listens,
            Does::Power { .. } | Does::Drive(_) | Does::Bridge(_) | Does::WriteChip { .. } => Effect::Sends,
            Does::Hear { .. } | Does::HearDoor { .. } => Effect::Sends,
            Does::Save { .. } => Effect::Changes,
        }
    }

    fn name(&self) -> &'static str {
        match &self.does {
            Does::Look => "pins.look",
            Does::Power { .. } => "pins.power",
            Does::Drive(_) => "pins.set",
            Does::Bridge(_) => "pins.serial",
            Does::Hear { .. } => "pins.monitor",
            Does::FindChips => "pins.chips",
            Does::ReadChip(_) => "pins.chip",
            Does::WriteChip { .. } => "pins.chip.write",
            Does::FindSfp => "pins.sfp",
            Does::HearDoor { .. } => "pins.door",
            Does::LookForModules => "pins.modules",
            Does::FreeName { .. } => "pins.name",
            Does::Save { .. } => "pins.save",
        }
    }
}

#[derive(Clone, PartialEq, Eq, Debug)]
#[allow(clippy::large_enum_variant, reason = "it is read at once, and there is no heap to put the names in")]
pub enum Found {
    Header(Look),
    /// 5 V, for whoever turned it on.
    Supply(Supply),
    /// Something else has the pins or the cable. The work then ends with `Busy`.
    Taken(Taken),
    /// A pin did not get to the level that it was given. The work then ends, and all of them are free again.
    Shorted(Pin),
    /// What the pin of [`Input`] reads.
    Level(Reading),
    /// What went through the adapter since the last time.
    Passed(Passed),
    Computer(Computer),
    /// What a serial output said.
    Said(Few),
    Broken(Broken),
    /// The addresses that answered in one round, a bit for each.
    Chips(u128),
    /// Data or clock never goes up.
    LinesLow,
    Registers {
        at: u8,
        bytes: [u8; 16],
    },
    /// There is none while nothing is there, or what is there makes no sense.
    Sfp(Result<Module, NoModule>),
    Code(Code),
    Modules {
        is_connected: bool,
    },
    FreeName(Line),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Look {
    pub supply: Supply,
    /// By the number of the hole, from 1.
    pub uses: [Use; Pin::PLACES],
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Reading {
    pub is_high: bool,
    /// Since the work began.
    pub changes: u32,
    /// In hundredths of a volt, where the pin can be measured.
    pub volts: Option<u16>,
}

/// A few bytes, in their order.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Few {
    bytes: [u8; 32],
    count: u8,
}

impl Few {
    pub const MOST: usize = 32;

    /// Takes as many as fit, and says how many.
    pub fn new(from: &[u8]) -> (Self, usize) {
        let count = from.len().min(Self::MOST);
        let mut bytes = [0; Self::MOST];
        bytes[..count].copy_from_slice(&from[..count]);
        (Self { bytes, count: count as u8 }, count)
    }

    pub fn bytes(&self) -> &[u8] {
        &self.bytes[..usize::from(self.count)]
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum NoModule {
    Nothing,
    /// Something answers, and it is no SFP module.
    Nonsense,
}

/// `#RRGGBB`.
pub(crate) fn hex(color: Rgb) -> Text<8> {
    let mut text = Text::default();
    color.say(&mut |color| text = Text::of(color));
    text
}

/// The color that a choice stands for, where it is one.
pub(crate) fn color(choice: TvColor, typed: Rgb) -> Option<Rgb> {
    if choice == TvColor::Typed { Some(typed) } else { choice.color() }
}
