// SPDX-License-Identifier: GPL-3.0-only

//! The part of a card file that a SLIX has, after the one of every tag. A line is only there for a model that has what it
//! says, as Momentum has it.

use oxiflipper_files::{Data, Error, Fault, Line, Part};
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

/// The keys of the passwords, in their order, and then the others.
const KEYS: [&str; 13] = [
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
];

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
        let (slix, model) = (self.slix, self.model);
        let passwords = Password::ALL
            .into_iter()
            .filter(move |password| model.has(*password))
            .map(|password| Line::Field(KEYS[password as usize], Data::Bytes(&slix.passwords[password as usize])));
        let only = move |models: &[Model], line| models.contains(&model).then_some(line);
        let slix2 = &[Model::Slix2][..];
        let hides = &[Model::SlixS, Model::SlixL, Model::Slix2][..];
        let switch = |key, is_on| Line::Field(key, Data::Switch(is_on));
        let capability = if slix.takes_any_password { ANY_PASSWORD } else { DEFAULT };
        let signature = slix.signature.as_ref().unwrap_or(&NO_SIGNATURE);
        let start = [
            Line::Comment("SLIX specific data"),
            Line::Comment(
                "SLIX capabilities field affects emulation modes. Possible options: Default, AcceptAllPasswords",
            ),
            Line::Field(CAPABILITIES, Data::Text(capability)),
            Line::Comment("Passwords are optional. If a password is omitted, a default value will be used"),
        ];
        let rest = [
            only(
                slix2,
                Line::Comment(
                    "This is the card's secp128r1 elliptic curve signature. It can not be calculated without knowing \
                     NXP's private key.",
                ),
            ),
            only(slix2, Line::Field(SIGNATURE, Data::Bytes(signature))),
            only(hides, switch(PRIVACY, slix.is_private)),
            only(slix2, Line::Comment("Protection pointer configuration")),
            only(slix2, Line::Field(POINTER, Data::Bytes(core::slice::from_ref(&slix.pointer)))),
            only(slix2, Line::Field(CONDITION, Data::Bytes(core::slice::from_ref(&slix.condition.0)))),
            Some(Line::Comment("SLIX Lock Bits")),
            Some(switch(LOCK_EAS, slix.is_eas_locked)),
            only(slix2, switch(LOCK_CONDITION, slix.is_condition_locked)),
            slix.has_eas.then_some(switch(EAS, true)),
        ];
        self.below.lines().chain(start).chain(passwords).chain(rest.into_iter().flatten())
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
            PRIVACY => self.slix.is_private = value.switches().one()?,
            POINTER => self.slix.pointer = value.bytes().one()?,
            CONDITION => self.slix.condition = Condition(value.bytes().one()?),
            LOCK_EAS => self.slix.is_eas_locked = value.switches().one()?,
            LOCK_CONDITION => self.slix.is_condition_locked = value.switches().one()?,
            EAS => self.slix.has_eas = value.switches().one()?,
            _ => self.slix.passwords[at] = value.bytes().all()?,
        }
        Ok(true)
    }

    fn finish(&mut self) -> Result<(), Fault> {
        self.below.finish()
    }
}
