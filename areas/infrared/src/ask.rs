// SPDX-License-Identifier: GPL-3.0-only

//! What the parts have in common of what a program asks for by the name of an operation.

use oxiflipper_design::Text;
use oxiflipper_infrared::{Message, Protocol};
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_signal::Carrier;

use crate::{
    Gave, Held, Infrared, Options,
    screen::Goal,
    work::{Given, Lengths, ROWS},
};

pub(crate) type Result<T> = core::result::Result<T, ProblemCode>;

pub(crate) fn whole<const BYTES: usize>(text: &str, problem: ProblemCode) -> Result<Text<BYTES>> {
    Text::whole(text).ok_or(problem)
}

/// A name that a file gives back as it is.
pub(crate) fn name(name: &str) -> Result<&str> {
    let is_one = !name.is_empty() && name.trim() == name && !name.chars().any(char::is_control);
    is_one.then_some(name).ok_or(ProblemCode::Invalid)
}

/// The carriers that the hardware can make, in hertz.
pub(crate) const POSSIBLE: core::ops::RangeInclusive<u32> = 10_000..=1_000_000;

/// The parts of a request that say a signal.
pub(crate) struct Said<'a> {
    pub protocol: &'a str,
    pub address: u32,
    pub command: u32,
    pub timings: &'a str,
    pub carrier: u32,
    pub duty: u32,
}

impl Said<'_> {
    pub fn signal(&self) -> Result<Given> {
        let Self { protocol, address, command, timings, carrier, duty } = *self;
        match (protocol, timings) {
            (protocol, "") => {
                let protocol = Protocol::named(protocol).ok_or(ProblemCode::Invalid)?;
                Message::new(protocol, address, command).map(Given::Message).ok_or(ProblemCode::Invalid)
            }
            ("", timings) => {
                let frequency = if carrier == 0 { Held::CARRIER.frequency } else { carrier };
                let duty = if duty == 0 { Held::CARRIER.duty } else { duty.saturating_mul(10_000) };
                if !POSSIBLE.contains(&frequency) || duty > 1_000_000 {
                    return Err(ProblemCode::Invalid);
                }
                Ok(Given::Raw(Carrier { frequency, duty }, Lengths::read(timings)?))
            }
            _ => Err(ProblemCode::Invalid),
        }
    }
}

impl Infrared {
    /// What a program asks for of this file. The screen comes from what it asks.
    pub fn at(path: &str, options: &Options) -> Result<Self> {
        Ok(Self::of(whole(path, ProblemCode::Invalid)?, Goal::Leave).with(options))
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
