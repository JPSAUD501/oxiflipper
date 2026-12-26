// SPDX-License-Identifier: GPL-3.0-only

//! Mitsubishi Electric.
//!
//! Every code has all that the remote knows. The remote does not keep whether the machine is on: one key turns it off,
//! and every other one turns it on. The protocol also has a clock and timers, in bytes that are zero here, as in
//! Momentum's app.
//!
//! Momentum's app keeps the settings in `/ext/apps_data/mitsubishi_ac_remote/settings.txt`.

use oxiflipper_files::{Data, Error, Line};

use crate::Code;
use crate::choice::choice;
use crate::code::Shape;
use crate::file::{Fields, Kept, Read, first_lines, number};

pub type Temperature = crate::Degrees<16, 31>;

/// What the remote is set to. The machine takes every one of these with every other.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Remote {
    pub mode: Mode,
    pub temperature: Temperature,
    pub fan: Fan,
    pub vane: Vane,
}

choice! {
    Mode {
        Heat = 0x08,
        Cool = 0x18,
        Dry = 0x10,
        Auto = 0x20,
    }
}

choice! {
    Fan {
        Auto = 0x80,
        One = 1,
        Two = 2,
        Three = 3,
        Four = 4,
        Silent = 5,
    }
}

choice! {
    /// Where the air goes.
    Vane {
        Auto = 0x40,
        Highest = 0x48,
        High = 0x50,
        Middle = 0x58,
        Low = 0x60,
        Lowest = 0x68,
        /// Up and down all the time.
        Swing = 0x78,
    }
}

const SHAPE: Shape = Shape { lead: [3400, 1750], mark: 450, zero: 420, one: 1300, end: 440, times: 2, gap: 17_100 };

impl Default for Remote {
    fn default() -> Self {
        Self { mode: Mode::Auto, temperature: Temperature::known::<23>(), fan: Fan::Auto, vane: Vane::Auto }
    }
}

impl Remote {
    /// Turns the machine on with these settings, or off.
    pub fn code(&self, is_on: bool) -> Code {
        // The mode is there twice, and the second time in another way.
        let again = match self.mode {
            Mode::Heat | Mode::Auto => 0x30,
            Mode::Dry => 0x32,
            Mode::Cool => 0x36,
        };
        let temperature = self.temperature.get() - Temperature::LEAST.get();
        let power = if is_on { 0x20 } else { 0 };
        let mut bytes = [0; 18];
        bytes[..5].copy_from_slice(&[0x23, 0xCB, 0x26, 0x01, 0x00]);
        bytes[5..10].copy_from_slice(&[power, self.mode as u8, temperature, again, self.fan as u8 | self.vane as u8]);
        bytes[17] = bytes.iter().fold(0, |sum: u8, byte| sum.wrapping_add(*byte));
        Code::new(&SHAPE, bytes)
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
            Line::Field("Vane", Data::Number(self.vane.number())),
        ]
    }
}

impl Kept for Remote {
    const FIELDS: &'static [(&'static str, Read)] =
        &[("Mode", number), ("Temperature", number), ("Fan", number), ("Vane", number)];

    fn of(fields: &Fields) -> Result<Self, Error> {
        Ok(Self {
            mode: fields.get("Mode", Mode::numbered)?,
            temperature: fields.get("Temperature", Temperature::numbered)?,
            fan: fields.get("Fan", Fan::numbered)?,
            vane: fields.get("Vane", Vane::numbered)?,
        })
    }
}
