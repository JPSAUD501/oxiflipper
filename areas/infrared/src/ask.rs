// SPDX-License-Identifier: GPL-3.0-only

//! What the parts have in common of what a program asks for by the name of an operation.

use oxiflipper_design::{Line, Text};
use oxiflipper_infrared::{Message, Protocol};
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_signal::Carrier;
use oxiflipper_ui::Wrong;

use crate::{
    Gave, Held, Infrared,
    screen::Screen,
    work::{Given, Lengths, NAME, ROWS},
};

pub(crate) type Result<T> = core::result::Result<T, Wrong>;

/// There is none with a longer name.
pub(crate) fn button(name: &str) -> Result<Text<NAME>> {
    Ok(Text::whole(name).ok_or(ProblemCode::NotFound)?)
}

/// A name that a file gives back as it is.
pub(crate) fn name<'a>(name: &'a str, field: &'static str) -> Result<&'a str> {
    let is_one = !name.is_empty() && name.trim() == name && !name.chars().any(char::is_control);
    is_one.then_some(name).ok_or(Wrong::value(field))
}

/// The carriers that the hardware can make, in hertz.
pub(crate) const POSSIBLE: core::ops::RangeInclusive<u32> = 10_000..=1_000_000;

/// The parts of a request that say a signal.
pub(crate) struct Said<'a> {
    pub protocol: &'a str,
    pub address: u32,
    pub command: u32,
    pub timings: &'a str,
    pub file: &'a str,
    pub carrier: u32,
    pub duty: u32,
    /// What the request calls the first five of them.
    pub fields: [&'static str; 5],
}

pub(crate) const FIELDS: [&str; 5] = ["protocol", "address", "command", "timings", "timings_file"];
pub(crate) const NEW_FIELDS: [&str; 5] =
    ["new_protocol", "new_address", "new_command", "new_timings", "new_timings_file"];

impl Said<'_> {
    pub fn signal(&self) -> Result<Given> {
        let Self { protocol, address, command, timings, file, carrier, duty, fields } = *self;
        let [a_protocol, an_address, a_command, its_timings, a_file] = fields;
        match (protocol, timings, file) {
            (protocol, "", "") => {
                let protocol = Protocol::named(protocol).ok_or(Wrong::value(a_protocol))?;
                let message = Message::new(protocol, address, command).ok_or_else(|| {
                    let is_address = Message::new(protocol, address, 0).is_none();
                    Wrong::value(if is_address { an_address } else { a_command })
                });
                message.map(Given::Message)
            }
            ("", timings, file) if timings.is_empty() || file.is_empty() => {
                let frequency = if carrier == 0 { Held::CARRIER.frequency } else { carrier };
                let duty = if duty == 0 { Held::CARRIER.duty } else { duty.saturating_mul(10_000) };
                if !POSSIBLE.contains(&frequency) {
                    return Err(Wrong::value("carrier"));
                }
                if duty > 1_000_000 {
                    return Err(Wrong::value("duty"));
                }
                let carrier = Carrier { frequency, duty };
                Ok(match file {
                    "" => Given::Raw(carrier, Lengths::read(timings, its_timings)?),
                    file => Given::File(carrier, Text::whole(file).ok_or(Wrong::too_long(a_file))?),
                })
            }
            // It is one of them.
            (_, "", _) => Err(Wrong::value(a_file)),
            _ => Err(Wrong::value(its_timings)),
        }
    }
}

impl Infrared {
    /// What a program asks for of this file.
    pub fn is_asked(&mut self, path: &str, screen: Screen) -> Result<()> {
        (self.path, self.screen) = (Line::whole(path).ok_or(Wrong::too_long("path"))?, screen);
        Ok(())
    }
}

impl Gave {
    pub fn add(&mut self, row: &str) {
        let before = self.text.as_str();
        let end = if before.is_empty() { "" } else { "\n" };
        if before.len() + end.len() + row.len() <= ROWS {
            self.text = Text::from_format(format_args!("{before}{end}{row}"));
        }
    }
}
