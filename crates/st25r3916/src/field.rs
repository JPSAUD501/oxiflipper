// SPDX-License-Identifier: GPL-3.0-only

use embedded_hal::spi::SpiDevice;
use oxiflipper_nfc::Technology;

use crate::registers::{Interrupts, Register, display, operation};
use crate::settings::{CARD_MODE, Settings};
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

const SHINES: u8 = operation::ON | operation::FIELD | operation::DETECTOR;

/// A field of the chip's own with nothing said on it, for who looks at the antenna. It is off when this goes.
pub struct Shining<'a, S: SpiDevice, L: Line>(Job<'a, S, L>);

impl<S: SpiDevice, L: Line> Radio<S, L> {
    pub async fn shine(&mut self) -> Result<Shining<'_, S, L>, Fault> {
        let mut job = Job(self);
        job.prepare().await?;
        job.0.turn_on(operation::DETECTOR).await?;
        Settings::reader(Technology::A).apply(&mut job.0.bus)?;
        job.0.bus.write(Register::Operation, &[SHINES])?;
        let mut shining = Shining(job);
        if shining.is_on()? { Ok(shining) } else { Err(Fault::Stuck) }
    }
}

impl<S: SpiDevice, L: Line> Shining<'_, S, L> {
    /// Whether the chip still has it on. One that lost its power has not. How strong the field is, this does not say.
    pub fn is_on(&mut self) -> Result<bool, Fault> {
        let [operation] = self.0.0.bus.read(Register::Operation)?;
        Ok(operation == SHINES && self.0.0.is_running()?)
    }
}
