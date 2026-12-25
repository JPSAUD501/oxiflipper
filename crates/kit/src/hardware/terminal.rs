// SPDX-License-Identifier: GPL-3.0-only

use crate::Refusal;

/// The terminal of the device, on a computer.
pub trait Terminal {
    /// While the app is open, a line that begins with `name` in the terminal is for the app, and what comes after it is a
    /// [`News::Command`](crate::News::Command). It [`Listens`](crate::Nature::Listens). The name of a command of the
    /// firmware is [`InUse`](Refusal::InUse).
    fn open(&mut self, name: &'static str) -> Result<(), Refusal>;

    /// Prints this, as an answer to the command that came last or on its own.
    fn print(&mut self, text: &str) -> Result<(), Refusal>;

    /// The answer is whole, and the terminal takes the next line.
    fn done(&mut self) -> Result<(), Refusal>;
}
