// SPDX-License-Identifier: GPL-3.0-only

//! Midea, and the many brands that it makes machines for. The remote is an RG10B(B)/BGEF or one like it.
//!
//! One code has all the settings, and a few others turn one thing on or off that the remote knows nothing more of. Three
//! bytes say it, each with its opposite after it. Others call this protocol Coolix, and write the same bits the other way
//! around: 0x4D is 0xB2 there.
//!
//! The protocol also has timers and a night mode. Their codes are not known here, nor in Momentum's app.
//!
//! Momentum's app keeps the settings in `/ext/apps_data/midea_ac_remote/settings.txt`.

use oxiflipper_files::{Data, Error, Line};

use crate::Code;
use crate::choice::choice;
use crate::code::Shape;
use crate::file::{Fields, Kept, Read, first_lines, number, yes_or_no};

pub type Temperature = crate::Degrees<17, 30>;

/// What the remote is set to. While the machine is off, settings change without a code, and go out as it is turned on.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Remote {
    is_on: bool,
    mode: Mode,
    temperature: Temperature,
    fan: Fan,
    is_silent: bool,
}

choice! {
    /// The machine chooses the fan in two of these, and has no temperature in another.
    Mode {
        Cool = 0,
        Dry = 1,
        Fan = 2,
        Heat = 3,
        Auto = 4,
    }
}

choice! {
    Fan {
        Low = 0b001,
        Medium = 0b010,
        High = 0b100,
        Auto = 0b101,
    }
}

/// What the machine does by itself, so that the remote cannot tell how it is now. Not every machine has all of them.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Command {
    /// The air goes from side to side, or stops doing that.
    Swing,
    /// The same, up and down.
    VerticalSwing,
    Turbo,
    /// The display of the machine, on or off.
    Display,
    /// That display shows the temperature of the room, or the one that is wanted.
    DisplayOther,
    /// The machine cleans itself, and is off for the remote.
    Clean,
}

const SHAPE: Shape = Shape { lead: [4400, 4400], mark: 560, zero: 560, one: 1600, end: 560, times: 2, gap: 5000 };

const SETTINGS: u8 = 0x4D;
const COMMAND: u8 = 0xAD;

/// From 17 to 30 degrees. From one to the next, only one bit is another.
const TEMPERATURES: [u8; 14] = [0x0, 0x8, 0xC, 0x4, 0x6, 0xE, 0xA, 0x2, 0x3, 0xB, 0x9, 0x1, 0x5, 0xD];
const NO_TEMPERATURE: u8 = 0x7;

impl Mode {
    /// Whether the person chooses the fan.
    pub const fn has_fan(self) -> bool {
        !matches!(self, Self::Dry | Self::Auto)
    }

    pub const fn has_temperature(self) -> bool {
        !matches!(self, Self::Fan)
    }

    /// Dry and Fan are the same here. What tells them apart is the fan, which is zero in the first.
    const fn bits(self) -> u8 {
        match self {
            Self::Cool => 0,
            Self::Auto => 1,
            Self::Dry | Self::Fan => 2,
            Self::Heat => 3,
        }
    }
}

impl Default for Remote {
    fn default() -> Self {
        Self {
            is_on: false,
            mode: Mode::Cool,
            temperature: Temperature::known::<22>(),
            fan: Fan::Auto,
            is_silent: false,
        }
    }
}

impl Remote {
    pub const fn is_on(&self) -> bool {
        self.is_on
    }

    pub const fn mode(&self) -> Mode {
        self.mode
    }

    /// None in a mode that has none.
    pub fn temperature(&self) -> Option<Temperature> {
        self.mode.has_temperature().then_some(self.temperature)
    }

    /// What the fan does, which is `Auto` where the machine chooses.
    pub fn fan(&self) -> Fan {
        if self.mode.has_fan() { self.fan } else { Fan::Auto }
    }

    /// Whether the machine was told to be silent. That ends with another mode or fan, and is not in the file.
    pub const fn is_silent(&self) -> bool {
        self.is_silent
    }

    /// All the settings.
    pub fn code(&self) -> Code {
        if !self.is_on {
            return settings(0xDE, NO_TEMPERATURE);
        }
        let fan = if self.mode.has_fan() { self.fan as u8 } else { 0 };
        let temperature = self.temperature().map_or(NO_TEMPERATURE, |temperature| {
            TEMPERATURES[usize::from(temperature.get() - Temperature::LEAST.get())]
        });
        settings(0xF8 | fan, self.mode.bits() << 4 | temperature)
    }

    pub fn set_power(&mut self, is_on: bool) -> Code {
        self.is_on = is_on;
        self.is_silent = false;
        self.code()
    }

    pub fn set_mode(&mut self, mode: Mode) -> Option<Code> {
        self.mode = mode;
        self.is_silent = false;
        self.is_on.then(|| self.code())
    }

    /// Nothing happens in a mode where the machine chooses the fan.
    pub fn set_fan(&mut self, fan: Fan) -> Option<Code> {
        if !self.mode.has_fan() {
            return None;
        }
        self.fan = fan;
        self.is_silent = false;
        self.is_on.then(|| self.code())
    }

    /// Nothing happens in a mode that has no temperature.
    pub fn set_temperature(&mut self, temperature: Temperature) -> Option<Code> {
        if !self.mode.has_temperature() {
            return None;
        }
        self.temperature = temperature;
        self.is_on.then(|| self.code())
    }

    /// There is no code that ends it, so the settings go out again for that. Nothing happens while the machine is off.
    pub fn set_silent(&mut self, is_silent: bool) -> Option<Code> {
        if !self.is_on {
            return None;
        }
        self.is_silent = is_silent;
        Some(if is_silent { command(0x0D) } else { self.code() })
    }

    /// Nothing happens while the machine is off.
    pub fn send(&mut self, what: Command) -> Option<Code> {
        if !self.is_on {
            return None;
        }
        if matches!(what, Command::Turbo | Command::Clean) {
            self.is_silent = false;
        }
        self.is_on = what != Command::Clean;
        Some(match what {
            Command::Swing => settings(0xD6, NO_TEMPERATURE),
            Command::VerticalSwing => command(0x06),
            Command::Turbo => command(0x08),
            Command::Display => command(0x14),
            Command::DisplayOther => command(0x04),
            Command::Clean => command(0x0A),
        })
    }

    /// The file that keeps it.
    pub fn lines(&self) -> [Line<'static>; 7] {
        let [kind, version, comment] = first_lines();
        [
            kind,
            version,
            comment,
            Line::Field("Mode", Data::Number(self.mode.number())),
            Line::Field("Temperature", Data::Number(self.temperature.get().into())),
            Line::Field("Fan", Data::Number(self.fan.number())),
            Line::Field("Power", Data::Number(self.is_on.into())),
        ]
    }
}

impl Kept for Remote {
    const FIELDS: &'static [(&'static str, Read)] =
        &[("Mode", number), ("Temperature", number), ("Fan", number), ("Power", number)];

    fn of(fields: &Fields) -> Result<Self, Error> {
        Ok(Self {
            is_on: fields.get("Power", yes_or_no)?,
            mode: fields.get("Mode", Mode::numbered)?,
            temperature: fields.get("Temperature", Temperature::numbered)?,
            fan: fields.get("Fan", Fan::numbered)?,
            is_silent: false,
        })
    }
}

fn settings(fan: u8, mode: u8) -> Code {
    with_opposites([SETTINGS, fan, mode])
}

fn command(number: u8) -> Code {
    with_opposites([COMMAND, 0xAF, number << 3 | 0x05])
}

fn with_opposites(bytes: [u8; 3]) -> Code {
    Code::new(&SHAPE, bytes.into_iter().flat_map(|byte| [byte, !byte]))
}
