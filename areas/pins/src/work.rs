// SPDX-License-Identifier: GPL-3.0-only

//! What the screens want done with the header, and what they hear of it, as values.

use oxiflipper_design::{Line, Text};
use oxiflipper_protocol::oxi::Effect;
use oxiflipper_ui::options::{Rgb, Value};

use crate::{
    door::Code,
    header::{Pin, Use},
    options::{Bits, Format, Level, Lines, Options, Parity, Port, StopBits, TvColor, Usb},
    sfp::Module,
};

/// The name of who has some pins, as it gave it.
pub type Holder = Text<32>;

/// One thing to do, and whether what has the pins or the cable makes room for it. Only the person says that, on a
/// question that names it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Work {
    pub does: Does,
    pub takes_over: bool,
}

/// What is `once` ends by itself, for a program that asked for it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Does {
    /// What each pin does, and 5 V.
    Look {
        once: bool,
    },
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
    FindChips {
        once: bool,
    },
    /// The first 256 registers of the chip, which stay in [`Held`](crate::Held) once all of them are there.
    ReadChip {
        address: u8,
    },
    /// The module that is there stays in [`Held`](crate::Held).
    FindSfp {
        once: bool,
    },
    /// Listens to a reader of doors, by both kinds of wiring at once.
    HearDoor {
        /// 5 V is on for the reader until this is over.
        gives_power: bool,
    },
    /// Whether an expansion module is connected.
    LookForModules {
        once: bool,
    },
    /// Finds the name that is free, from the one that is wanted.
    FreeName {
        wanted: Line,
    },
    /// Writes a new file. One that is there already stays, and that is [`Exists`](crate::EXISTS).
    Save {
        name: Line,
        keep: Keep,
    },
}

/// What every pin that is not free does. It holds for as long as the work goes on, and then each is free again.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Drive {
    /// Sets of [`Pin::bit`].
    pub high: u8,
    pub low: u8,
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

/// A pin that is only read.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Input {
    pub pin: Pin,
    pub pull: Pull,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Pull {
    #[default]
    None,
    Up,
    Down,
}

impl Drive {
    pub const fn is_driving(&self) -> bool {
        self.high | self.low != 0 || self.wave.is_some()
    }
}

/// How the adapter works.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Bridge {
    /// There is none while it is the one that the computer asks for.
    pub speed: Option<u32>,
    pub format: Format,
    pub pins: Port,
    pub lines: Lines,
    /// RTS and DTR are upside down.
    pub inverts: bool,
    /// The level at which a transceiver of RS-485 sends, on pin 4.
    pub sends_at: Option<Level>,
    pub usb: Usb,
}

impl Bridge {
    pub(crate) fn of(options: &Options) -> Self {
        let speed = u32::try_from(options.serial_speed.get()).ok().filter(|_| !options.serial_follows);
        let has_pin = options.serial_rs485 != crate::options::Direction::None;
        Self {
            speed,
            format: options.serial_format,
            pins: options.serial_pins,
            lines: lines(options),
            inverts: options.serial_inverts,
            sends_at: has_pin.then_some(options.serial_sends_at),
            usb: options.serial_usb,
        }
    }
}

/// Where RTS and DTR go. A pin cannot be one of them and serial as well.
pub(crate) fn lines(options: &Options) -> Lines {
    match (options.serial_pins, options.serial_lines) {
        (Port::Second, Lines::C0C1) => Lines::None,
        (_, lines) => lines,
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct SerialLine {
    pub speed: u32,
    pub bits: Bits,
    pub parity: Parity,
    pub stop: StopBits,
    pub pins: Port,
}

impl SerialLine {
    pub(crate) fn of(options: &Options) -> Self {
        Self {
            speed: u32::try_from(options.monitor_speed.get()).unwrap_or_default(),
            bits: options.monitor_bits,
            parity: options.monitor_parity,
            stop: options.monitor_stop,
            pins: options.monitor_pins,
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
            Does::Look { .. } | Does::LookForModules { .. } | Does::FreeName { .. } => Effect::Reads,
            Does::FindChips { .. } | Does::ReadChip { .. } | Does::FindSfp { .. } => Effect::Listens,
            Does::Drive(drive) if !drive.is_driving() => Effect::Listens,
            Does::Hear { echoes: false, .. } | Does::HearDoor { gives_power: false } => Effect::Listens,
            Does::Power { .. } | Does::Drive(_) | Does::Bridge(_) | Does::Hear { .. } | Does::HearDoor { .. } => {
                Effect::Sends
            }
            Does::Save { .. } => Effect::Changes,
        }
    }

    fn name(&self) -> &'static str {
        match &self.does {
            Does::Look { .. } => "pins.look",
            Does::Power { .. } => "pins.power",
            Does::Drive(_) => "pins.set",
            Does::Bridge(_) => "pins.serial",
            Does::Hear { .. } => "pins.monitor",
            Does::FindChips { .. } => "pins.chips",
            Does::ReadChip { .. } => "pins.chip",
            Does::FindSfp { .. } => "pins.sfp",
            Does::HearDoor { .. } => "pins.door",
            Does::LookForModules { .. } => "pins.modules",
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
    /// Something else has the pins or the cable. The work ends after this.
    Taken {
        by: Holder,
        /// It is a program on the cable, and not something on the pins.
        is_cable: bool,
    },
    /// A pin did not get to the level that it was given. All of them are free again.
    Shorted(Pin),
    /// What the pin of [`Input`] reads.
    Level(Reading),
    /// What went through the adapter since the last time.
    Passed(Passed),
    Computer(Computer),
    /// What a serial output said.
    Said(Said),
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
    /// From hole 1 to 18.
    pub uses: [Use; 18],
}

/// 5 V on pin 1.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Supply {
    #[default]
    Off,
    On,
    Failed(Fault),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Fault {
    TooMuchCurrent,
    BatteryLow,
    /// The charger cannot give 5 V while the cable charges the battery.
    Charging,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Reading {
    pub is_high: bool,
    /// Since the work began.
    pub changes: u32,
    /// In hundredths of a volt, where the pin can be measured.
    pub volts: Option<u16>,
}

/// In bytes.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Passed {
    pub to_pin: u32,
    pub from_pin: u32,
    /// Those that the computer did not take in time.
    pub lost: u32,
}

/// The other end of the adapter.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Computer {
    #[default]
    Unplugged,
    /// No program opened the port yet.
    Closed,
    /// The speed that the program asks for.
    Open(u32),
}

/// A few bytes of text.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Said {
    bytes: [u8; 32],
    count: u8,
}

impl Said {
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

/// What went wrong on a serial line, where it did.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Broken {
    /// No stop bit where one had to be.
    Frame,
    Noise,
    /// One was not read in time.
    Missed,
    Parity,
    /// Nothing went wrong: the line went quiet.
    Quiet,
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
