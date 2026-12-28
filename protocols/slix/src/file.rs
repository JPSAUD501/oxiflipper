// SPDX-License-Identifier: GPL-3.0-only

//! The part of a card file that a SLIX has, after the one of every tag. A line is only there for a model that has what it
//! says, as Momentum has it.

use oxiflipper_files::{Data, Error, Fault, Line, Part, Value};
use oxiflipper_iso15693::Card;
use oxiflipper_nfc::Protocol;
use oxiflipper_nfc::file::{Head, Load, Stored};

use crate::{Condition, Model, Password, Slix};

const CAPABILITIES: &str = "Capabilities";
const DEFAULT: &str = "Default";
const ANY_PASSWORD: &str = "AcceptAllPasswords";
const SIGNATURE: &str = "Signature";
const PRIVACY: &str = "Privacy Mode";
const POINTER: &str = "Protection Pointer";
const CONDITION: &str = "Protection Condition";
const LOCK_EAS: &str = "Lock EAS";
const LOCK_CONDITION: &str = "Lock PPL";
/// Only in our files, for a tag that rings. Momentum does not ask a tag for it, and skips lines that it does not know.
const EAS: &str = "EAS";

/// Only in our files, for a tag whose answers got lost.
const LOST: &str = "SLIX data not complete";

/// The keys of the passwords, in their order, and then the others.
const KEYS: [&str; 14] = [
    "Password Read",
    "Password Write",
    "Password Privacy",
    "Password Destroy",
    "Password EAS",
    CAPABILITIES,
    SIGNATURE,
    PRIVACY,
    POINTER,
    CONDITION,
    LOCK_EAS,
    LOCK_CONDITION,
    EAS,
    LOST,
];

const LINES: usize = 20;

/// What the file has for a signature that nobody read.
const NO_SIGNATURE: [u8; 32] = [0; 32];

/// A tag on its way into a file.
#[derive(Clone, Copy, Debug)]
pub struct Saving<'a> {
    below: oxiflipper_iso15693::Saving<'a>,
    card: &'a Card,
    slix: &'a Slix,
    model: Model,
}

impl<'a> Saving<'a> {
    /// None is for a card whose number is not one of a SLIX.
    pub fn new(card: &'a Card, slix: &'a Slix) -> Option<Self> {
        let below = oxiflipper_iso15693::Saving::new(card);
        Model::of(card.uid).map(|model| Self { below, card, slix, model })
    }

    /// A line by its place among all that there can be. None is one that this model does not have.
    fn line(&self, at: usize) -> Option<Line<'_, &'static str>> {
        let slix = self.slix;
        let is_slix2 = self.model == Model::Slix2;
        let (is_there, line) = match at {
            0 => (true, Line::Comment("SLIX specific data")),
            1 => (
                true,
                Line::Comment(
                    "SLIX capabilities field affects emulation modes. Possible options: Default, AcceptAllPasswords",
                ),
            ),
            2 => {
                let capability = if slix.takes_any_password { ANY_PASSWORD } else { DEFAULT };
                (true, Line::Field(CAPABILITIES, Data::Text(capability)))
            }
            3 => {
                (true, Line::Comment("Passwords are optional. If a password is omitted, a default value will be used"))
            }
            4..9 => {
                let password = Password::ALL[at - 4];
                let bytes = &slix.passwords[password as usize];
                (self.model.has(password), Line::Field(KEYS[password as usize], Data::Bytes(bytes)))
            }
            9 => (
                is_slix2,
                Line::Comment(
                    "This is the card's secp128r1 elliptic curve signature. It can not be calculated without knowing \
                     NXP's private key.",
                ),
            ),
            10 => {
                let signature = slix.signature.as_ref().unwrap_or(&NO_SIGNATURE);
                (is_slix2, Line::Field(SIGNATURE, Data::Bytes(signature)))
            }
            11 => (self.model.has(Password::Privacy), Line::Field(PRIVACY, Data::Switch(slix.is_private))),
            12 => (is_slix2, Line::Comment("Protection pointer configuration")),
            13 => (is_slix2, Line::Field(POINTER, Data::Bytes(core::slice::from_ref(&slix.pointer)))),
            14 => (is_slix2, Line::Field(CONDITION, Data::Bytes(core::slice::from_ref(&slix.condition.0)))),
            15 => (true, Line::Comment("SLIX Lock Bits")),
            16 => (true, Line::Field(LOCK_EAS, Data::Switch(slix.is_eas_locked))),
            17 => (is_slix2, Line::Field(LOCK_CONDITION, Data::Switch(slix.is_condition_locked))),
            18 => (slix.has_eas, Line::Field(EAS, Data::Switch(true))),
            _ => (slix.has_lost, Line::Field(LOST, Data::Switch(true))),
        };
        is_there.then_some(line)
    }
}

impl Stored for Saving<'_> {
    type Key = &'static str;

    fn protocol(&self) -> Protocol {
        Protocol::Slix
    }

    fn uid(&self) -> &[u8] {
        &self.card.uid
    }

    fn part(&self) -> impl Iterator<Item = Line<'_, Self::Key>> {
        self.below.lines().chain((0..LINES).filter_map(|at| self.line(at)))
    }
}

/// Reads the part of a file that a SLIX has, and the one below it.
#[derive(Debug)]
pub struct Loading<'a> {
    below: oxiflipper_iso15693::Loading<'a>,
    slix: &'a mut Slix,
    /// A bit for each of the [`KEYS`] that was there.
    seen: u16,
}

impl<'a> Loading<'a> {
    pub fn new(card: &'a mut Card, slix: &'a mut Slix) -> Self {
        Self { below: oxiflipper_iso15693::Loading::new(card), slix, seen: 0 }
    }
}

fn switch(value: Value<'_>) -> Result<bool, Error> {
    value.switches().one()
}

impl Load for Loading<'_> {
    fn open(&mut self, head: &Head) -> Result<(), Fault> {
        *self.slix = Slix::new();
        self.seen = 0;
        self.below.open(head)?;
        if Model::of(self.below.card().uid).is_some() { Ok(()) } else { Err(Fault::OutOfRange) }
    }

    fn read(&mut self, part: &Part<'_>) -> Result<bool, Error> {
        if self.below.read(part)? {
            return Ok(true);
        }
        let Some(field) = part.field else { return Ok(false) };
        let Some(at) = KEYS.iter().position(|key| *key == field.key) else { return Ok(false) };
        if self.seen >> at & 1 != 0 {
            return Ok(true);
        }
        self.seen |= 1 << at;
        let value = field.value;
        match field.key {
            CAPABILITIES => {
                self.slix.takes_any_password = match value.text()? {
                    DEFAULT => false,
                    ANY_PASSWORD => true,
                    _ => return Err(value.error(Fault::Unknown)),
                };
            }
            SIGNATURE => self.slix.signature = Some(value.bytes().all()?).filter(|bytes| *bytes != NO_SIGNATURE),
            PRIVACY => self.slix.is_private = switch(value)?,
            POINTER => self.slix.pointer = value.bytes().one()?,
            CONDITION => self.slix.condition = Condition(value.bytes().one()?),
            LOCK_EAS => self.slix.is_eas_locked = switch(value)?,
            LOCK_CONDITION => self.slix.is_condition_locked = switch(value)?,
            EAS => self.slix.has_eas = switch(value)?,
            LOST => self.slix.has_lost = switch(value)?,
            _ => self.slix.passwords[at] = value.bytes().all()?,
        }
        Ok(true)
    }

    fn finish(&mut self) -> Result<(), Fault> {
        self.below.finish()
    }
}
