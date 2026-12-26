// SPDX-License-Identifier: GPL-3.0-only

//! The reader's half of [`Near`](oxiflipper_ports::Near). The other half is the device as a card, which needs the lines
//! of the chip as plain wires too, and has no driver yet.

use oxiflipper_nfc::Reader;
use oxiflipper_ports::NearFault;
use oxiflipper_st25r3916::Fault;

use crate::radios::nfc::{Nfc, Parts, nfc};

/// The radio of cards, for one job. The next job makes a new one, which sets the chip up for the battery as it is then.
pub struct Antenna<'b>(Nfc<'b>);

impl<'b> Antenna<'b> {
    pub fn new(parts: Parts<'b>) -> Self {
        Self(nfc(parts))
    }

    /// Lets a reader talk to what is on the back, until it has nothing more to say. The field is off after it, also when
    /// this is dropped halfway.
    pub async fn talk(&mut self, reader: &mut dyn Reader) -> Result<(), NearFault> {
        self.0.reading().talk(reader).await.map_err(|fault| match fault {
            Fault::Bus => NearFault::Bus,
            Fault::WrongChip(_) => NearFault::WrongChip,
            Fault::Oscillator => NearFault::Oscillator,
            Fault::Stuck => NearFault::Stuck,
        })
    }
}
