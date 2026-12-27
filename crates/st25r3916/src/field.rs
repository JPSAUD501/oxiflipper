// SPDX-License-Identifier: GPL-3.0-only

use embedded_hal::spi::SpiDevice;

use crate::registers::{Interrupts, Register, display, operation};
use crate::settings::CARD_MODE;
use crate::{Fault, Job, Line, Radio};

/// Looks for the field of another reader, and says nothing to it. The chip rests when this goes.
///
/// The oscillator runs meanwhile, as in Momentum. Only [`Radio::emulate`] waits for a field without it.
pub struct Watching<'a, S: SpiDevice, L: Line> {
    job: Job<'a, S, L>,
    /// What was said last.
    is_there: Option<bool>,
}

impl<S: SpiDevice, L: Line> Radio<S, L> {
    pub async fn watch(&mut self) -> Result<Watching<'_, S, L>, Fault> {
        let mut job = Job(self);
        job.prepare().await?;
        job.0.turn_on(operation::DETECTOR).await?;
        job.0.bus.write(Register::Mode, &[CARD_MODE])?;
        job.0.bus.listen_for(Interrupts::FIELD_ON.or(Interrupts::FIELD_OFF))?;
        Ok(Watching { job, is_there: None })
    }
}

impl<S: SpiDevice, L: Line> Watching<'_, S, L> {
    /// Whether a field is there. The first time it answers at once, and then when it is another answer.
    pub async fn change(&mut self) -> Result<bool, Fault> {
        loop {
            let is_there = self.job.0.display()? & display::OTHER_FIELD != 0;
            if self.is_there.replace(is_there) != Some(is_there) {
                // Where no chip is, the line of the bus is high, and that would be a field.
                self.job.0.bus.identify()?;
                return Ok(is_there);
            }
            self.job.0.attend().await?;
        }
    }
}
