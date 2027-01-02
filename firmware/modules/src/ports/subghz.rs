// SPDX-License-Identifier: GPL-3.0-only

#![cfg(any(not(feature = "code"), feature = "subghz"))]

pub use oxiflipper_area_subghz::{self as subghz, Subghz};
use oxiflipper_area_subghz::{Remembers, Tools, Work};
use oxiflipper_ports::{
    Clock, Files, Gps, Radio, Random,
    codes::{Cipher, Codes},
};
use oxiflipper_ui::{NewNames, Permit};

/// See [`Tools`] for what each of them is for.
pub struct SubghzPorts<'p> {
    pub files: Files<'p>,
    pub clock: &'p dyn Clock,
    pub radio: &'p mut dyn Radio,
    pub gps: &'p mut dyn Gps,
    pub cipher: &'p mut dyn Cipher,
    pub codes: &'p mut dyn Codes,
    pub ears: &'p mut dyn Remembers,
    pub random: &'p dyn Random,
    pub names: NewNames,
}

impl<'p> SubghzPorts<'p> {
    pub(crate) fn tools<'t>(
        &'t mut self,
        permit: Option<&'t Permit>,
        change: &'t dyn Fn() -> Option<Work>,
    ) -> Tools<'t, Permit> {
        let Self { files, clock, radio, gps, cipher, codes, ears, random, names } = self;
        Tools {
            files: files.again(),
            clock: *clock,
            radio: *radio,
            gps: *gps,
            cipher: *cipher,
            codes: *codes,
            ears: *ears,
            random: *random,
            permit,
            names: *names,
            change,
        }
    }
}
