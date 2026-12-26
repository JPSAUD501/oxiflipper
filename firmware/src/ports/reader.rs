// SPDX-License-Identifier: GPL-3.0-only

//! A reader of doors on the header.

#![allow(dead_code, reason = "no job listens to a door yet")]

use core::task::{Context, Poll};

use oxiflipper_ports::{DoorCode, DoorReader, Taken};

use crate::header::{
    Header,
    door::{Door, Said},
};

/// It takes the three pins when somebody listens, and gives them back when nobody does. The job has the turns: the pins,
/// the bench for the contact, and the serial port for the line of pin 2.
pub struct DoorPort<'h> {
    header: &'h Header<'h>,
    door: Option<Door<'h>>,
    /// What went wrong last, because a bad contact says the same thing ten times a second.
    wrong: Option<Said>,
}

impl<'h> DoorPort<'h> {
    pub const fn new(header: &'h Header<'h>) -> Self {
        Self { header, door: None, wrong: None }
    }
}

impl DoorReader for DoorPort<'_> {
    /// What works in the background made room when the job took its turns. Another tool of the same job never does, and it
    /// has no name here.
    fn begin(&mut self, _takes_over: bool) -> Result<(), Taken> {
        self.rest();
        self.door = Some(Door::new(self.header).map_err(|_| Taken::default())?);
        Ok(())
    }

    /// Only what is right. The rest goes to the log, because a wrong number would open nothing and say nothing.
    fn poll_code(&mut self, cx: &mut Context<'_>) -> Poll<DoorCode> {
        let Some(door) = &mut self.door else { return Poll::Pending };
        loop {
            let said = core::task::ready!(door.poll_hear(cx));
            match said {
                Said::Card(bits) => {
                    self.wrong = None;
                    return Poll::Ready(DoorCode { value: bits.value, bits: bits.count, is_key: false });
                }
                Said::Key(rom) => {
                    self.wrong = None;
                    return Poll::Ready(DoorCode { value: u64::from_be_bytes(rom.0), bits: 64, is_key: true });
                }
                Said::NoCard(_) | Said::NoKey(_) | Said::Keys => {
                    if self.wrong.replace(said) != Some(said) {
                        defmt::warn!("no code of a door: {}", defmt::Debug2Format(&said));
                    }
                }
            }
        }
    }

    fn rest(&mut self) {
        (self.door, self.wrong) = (None, None);
    }
}
