// SPDX-License-Identifier: GPL-3.0-only

//! What the screens want done with the header, and what they hear of it, as values.

use oxiflipper_design::{Line, Text};
pub use oxiflipper_ports::{
    Bridge, Broken, Computer, Fault, Holder, ModuleEnd, Passed, Pin, PinSet, Pull, SerialLine, Supply, Taken, Uart,
    Unread, Use,
};
use oxiflipper_protocol::oxi::Effect;
use oxiflipper_ui::{
    Needs, NewNames, Stays,
    options::{Rgb, Value},
};

use crate::{door::Code, options::TvColor, sfp::Module};

/// One thing to do, and whether what has the pins or the cable makes room for it. Only the person says that, on a
/// question that names it.
#[derive(Clone, PartialEq, Eq, Debug, Stays)]
pub struct Work {
    pub does: Does,
    pub takes_over: bool,
    pub until: Until,
}

/// When something that would go on is over.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Stays)]
pub enum Until {
    /// When nobody wants it any more.
    #[default]
    Stopped,
    /// With the first thing that it finds.
    Once,
    /// With so many of them.
    Found(u8),
    /// After so many milliseconds.
    After(u32),
}

#[derive(Clone, PartialEq, Eq, Debug, Stays)]
#[allow(clippy::large_enum_variant, reason = "there is no heap to put the bytes in")]
pub enum Does {
    /// What each pin does, and 5 V.
    Look,
    /// Turns 5 V on or off, and is over.
    Power {
        is_on: bool,
    },
    /// Gives 5 V for as long as it goes on, whatever is on the screen.
    FiveVolts,
    /// The 3.3 V of pin 9, which stay so after it. The card is let go before they go off, and found again after they come.
    LowRail {
        is_on: bool,
    },
    Drive(Drive),
    /// The adapter from serial to USB.
    Bridge {
        how: Bridge,
        /// What a program has to say through it.
        sends: Option<Outgoing>,
    },
    /// Listens to a serial output.
    Hear {
        line: SerialLine,
        /// Each byte goes back to where it came from.
        echoes: bool,
    },
    /// Says something to the other side of a serial line, and listens to what it answers. Only a program asks for this.
    Talk(Talk),
    /// Asks each address whether a chip is there.
    FindChips,
    /// The registers of the chip, which stay in [`Held`](crate::Held) once all of them are there.
    ReadChip(ChipPart),
    /// Only a program asks for this.
    WriteChip {
        address: u8,
        at: Register,
        bytes: Many<256>,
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
        /// It is only what the thing is, and the name is made of it in this way.
        names: Option<NewNames>,
    },
    /// Writes a new file. One that is there already stays, and the work ends with `Exists`.
    Save {
        name: Line,
        keep: Keep,
    },
}

/// What every pin that is not free does. It holds for as long as the work goes on, and then each is free again.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Stays)]
pub struct Drive {
    /// Sets of [`Pin::bit`].
    pub high: PinSet,
    pub low: PinSet,
    pub wave: Option<Wave>,
    pub reads: Option<Input>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub struct Wave {
    pub pin: Pin,
    pub hertz: u32,
    /// How much of the time it is high, in percent.
    pub pulse: u8,
}

/// A pin that is only read.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub struct Input {
    pub pin: Pin,
    pub pull: Pull,
    /// Whether each change is told with its time, and not only counted.
    pub times: bool,
}

impl Drive {
    pub const fn is_driving(&self) -> bool {
        self.high | self.low != 0 || self.wave.is_some()
    }
}

/// One thing to say on a serial line, and how long to wait for the answer. It is over when [`Talk::MOST`] bytes came.
#[derive(Clone, PartialEq, Eq, Debug, Stays)]
pub struct Talk {
    pub line: SerialLine,
    /// What RTS and DTR do before that, one after the other. They stay as the last one has them.
    pub steps: [Option<Raised>; Self::STEPS],
    /// It can be nothing.
    pub says: Many<{ Self::MOST }>,
    /// In milliseconds, from when all was said. Without one it goes on.
    pub waits: Option<u32>,
    /// It is over earlier once something came, and then nothing for so many milliseconds.
    pub quiet: Option<u32>,
}

/// Which of the two lines are raised, and for how many milliseconds.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub struct Raised {
    pub rts: bool,
    pub dtr: bool,
    pub ms: u16,
}

impl Talk {
    pub const MOST: usize = 512;
    pub const STEPS: usize = 8;

    /// Whether the other side sees anything of it.
    pub fn is_sending(&self) -> bool {
        !self.says.bytes().is_empty() || self.steps.iter().any(Option::is_some)
    }
}

/// Some registers of a chip.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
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
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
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
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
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
            Does::Talk(talk) if !talk.is_sending() => Effect::Listens,
            Does::Power { .. } | Does::Drive(_) | Does::Bridge { .. } | Does::WriteChip { .. } => Effect::Sends,
            Does::Hear { .. } | Does::Talk(_) | Does::HearDoor { .. } => Effect::Sends,
            Does::FiveVolts | Does::LowRail { .. } => Effect::Sends,
            Does::Save { .. } => Effect::Changes,
        }
    }

    fn needs(&self) -> Needs {
        match &self.does {
            Does::Drive(drive) => {
                let is_used = |pin: &Pin| (drive.high | drive.low) & pin.bit() != 0;
                let waves = drive.wave.map(|wave| match wave.pin {
                    Pin::A7 => Needs::PULSES_A7,
                    Pin::A4 => Needs::PULSES_A4,
                    pin => of(pin),
                });
                all(Pin::ALL
                    .into_iter()
                    .filter(is_used)
                    .map(of)
                    .chain(waves)
                    .chain(drive.reads.map(|input| heard(input.pin))))
            }
            Does::Bridge { how: Bridge { uart, lines, sends_high, .. }, .. }
            | Does::Hear { line: SerialLine { uart, lines, sends_high, .. }, .. }
            | Does::Talk(Talk { line: SerialLine { uart, lines, sends_high, .. }, .. }) => {
                let turns = sends_high.map(|_| Needs::PIN_A4);
                all([port(*uart)].into_iter().chain(lines.iter().flatten().copied().map(of)).chain(turns))
            }
            Does::FindChips | Does::ReadChip(_) | Does::WriteChip { .. } | Does::FindSfp => Needs::I2C,
            // One of its wires is the contact of the iButton.
            Does::HearDoor { .. } => all([Needs::IBUTTON, Needs::PIN_A7, Needs::PIN_A4]),
            Does::LookForModules => Needs::SERIAL,
            Does::Look | Does::Power { .. } | Does::FiveVolts | Does::LowRail { .. } => Needs::NOTHING,
            Does::FreeName { .. } | Does::Save { .. } => Needs::NOTHING,
        }
    }

    fn name(&self) -> &'static str {
        match &self.does {
            Does::Look => "pins.look",
            Does::Power { .. } => "pins.power",
            Does::FiveVolts => "pins.power.on",
            Does::LowRail { .. } => "pins.power.low",
            Does::Drive(_) => "pins.set",
            Does::Bridge { .. } => "pins.serial",
            Does::Hear { .. } => "pins.monitor",
            Does::Talk(_) => "pins.monitor.talk",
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

    /// The adapter goes on as it is when there is something to say through it.
    fn becomes(&self, next: &Self) -> bool {
        match (&self.does, &next.does) {
            (Does::Bridge { how, .. }, Does::Bridge { how: next_how, .. }) => {
                how == next_how && (self.takes_over, self.until) == (next.takes_over, next.until)
            }
            _ => false,
        }
    }
}

const fn of(pin: Pin) -> Needs {
    match pin {
        Pin::A7 => Needs::PIN_A7,
        Pin::A6 => Needs::PIN_A6,
        Pin::A4 => Needs::PIN_A4,
        Pin::B3 => Needs::PIN_B3,
        Pin::B2 => Needs::PIN_B2,
        Pin::C3 => Needs::PIN_C3,
        Pin::C1 => Needs::PIN_C1,
        Pin::C0 => Needs::PIN_C0,
        Pin::B6 => Needs::PIN_TX,
        Pin::B7 => Needs::PIN_RX,
        // Whoever has one of these two has its wire.
        Pin::B14 => Needs::IBUTTON,
        Pin::B9 => Needs::INFRARED,
        Pin::B8 => Needs::SPEAKER,
        Pin::A13 | Pin::A14 => Needs::NOTHING,
    }
}

/// The same, for one that somebody listens to.
const fn heard(pin: Pin) -> Needs {
    match pin {
        // What says that it changed is the bench's, and without it most changes go by unseen.
        Pin::B2 => Needs::EDGES_B2,
        pin => of(pin),
    }
}

const fn port(uart: Uart) -> Needs {
    match uart {
        Uart::First => Needs::SERIAL,
        Uart::Second => Needs::SERIAL_C,
    }
}

/// What two of them share is in the first one.
fn all(needs: impl IntoIterator<Item = Needs>) -> Needs {
    needs.into_iter().fold(Needs::NOTHING, |all, one| all.and(one).unwrap_or(all))
}

#[derive(Clone, PartialEq, Eq, Debug, Stays)]
#[allow(clippy::large_enum_variant, reason = "it is read at once, and there is no heap to put the names in")]
pub enum Found {
    Header(Look),
    /// 5 V, for whoever turned it on.
    Supply(Supply),
    /// What is on pin 1 after that, in hundredths of a volt.
    Volts(u16),
    /// The 3.3 V went on or off.
    LowRail(bool),
    /// Something else has the pins or the cable. The work then ends with `Busy`.
    Taken(Taken),
    /// A pin did not get to the level that it was given. The work then ends, and all of them are free again.
    Shorted(Pin),
    /// What the pin of [`Input`] reads.
    Level(Reading),
    /// How long that pin stayed at one level each time, in microseconds, the oldest first.
    Stays(Lengths),
    /// What went through the adapter since the last time.
    Passed(Passed),
    Computer(Computer),
    /// All of [`Outgoing`] with this number went out to the pin.
    Sent(u32),
    /// What a serial output said.
    Said(Few),
    /// All that there was to say went out.
    SaidAll,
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
    /// Something came from the reader of doors, and it is no code.
    Unread(Unread),
    Modules(Expansion),
    FreeName(Line),
}

#[derive(Clone, PartialEq, Eq, Debug, Default, Stays)]
pub struct Look {
    pub supply: Supply,
    /// From hole 1 to 18, and then the speaker and the infrared light.
    pub uses: [Use; Pin::PLACES],
    /// Who has those that are in use.
    pub user: Option<Holder>,
}

/// The expansion modules.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Stays)]
pub struct Expansion {
    /// The one that is there.
    pub connected: Option<Connected>,
    /// Why the last one is not there any more.
    pub last_end: Option<ModuleEnd>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub struct Connected {
    /// In baud.
    pub speed: u32,
    pub seconds: u32,
}

/// Some times between two changes of a pin.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub struct Lengths {
    pub us: [u32; Self::MOST],
    pub count: usize,
}

impl Lengths {
    pub const MOST: usize = 32;

    pub fn all(&self) -> &[u32] {
        self.us.get(..self.count).unwrap_or(&self.us)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub struct Reading {
    pub is_high: bool,
    /// Since the work began.
    pub changes: u32,
    /// In hundredths of a volt, where the pin can be measured.
    pub volts: Option<u16>,
}

/// What goes out on the pin of the adapter, and its number, so that the same bytes twice are two.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub struct Outgoing {
    pub number: u32,
    pub bytes: Many<64>,
}

/// Up to so many bytes, in their order.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub struct Many<const MOST: usize> {
    bytes: [u8; MOST],
    count: u16,
}

pub type Few = Many<32>;

impl<const MOST: usize> Many<MOST> {
    pub const MOST: usize = MOST;

    /// Takes as many as fit, and says how many.
    pub fn new(from: &[u8]) -> (Self, usize) {
        let count = from.len().min(MOST);
        let mut bytes = [0; MOST];
        bytes[..count].copy_from_slice(&from[..count]);
        (Self { bytes, count: count as u16 }, count)
    }

    pub fn bytes(&self) -> &[u8] {
        &self.bytes[..usize::from(self.count)]
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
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
