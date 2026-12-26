// SPDX-License-Identifier: GPL-3.0-only

use crate::Refusal;

/// The terminal of the device, on a computer.
///
/// A line for the app comes as a [`News::Command`](crate::News::Command). The app prints its answer, in as many pieces and
/// for as long as it wants, and ends it with [`done`](Self::done). Until then the terminal is the app's, and nothing else
/// that is typed comes as a line. Ctrl+C always ends the answer, and so does a computer that goes away, and the lock:
/// [`News::Interrupted`](crate::News::Interrupted) says so, and an app that is at work for it stops.
///
/// [`terminal`](crate::terminal) has the colors and the cursor, as texts to print.
pub trait Terminal {
    /// While the app is open, a line that begins with `name` in the terminal is for the app, and what comes after it is a
    /// [`News::Command`](crate::News::Command). It [`Listens`](crate::Nature::Listens). The name of a command of the
    /// firmware is [`InUse`](Refusal::InUse). An app with an [`App::COMMAND`](crate::App::COMMAND) does not call this: its
    /// lines come by themselves.
    fn open(&mut self, name: &str) -> Result<(), Refusal>;

    /// Prints this, as an answer to the command that came last or on its own, and says how many bytes of it there was room
    /// for. A letter is never cut. When it was not all, [`News::Room`](crate::News::Room) says that there is more room.
    fn print(&mut self, text: &str) -> Result<usize, Refusal>;

    /// Until the answer is done, each key that is pressed comes as a [`News::Key`](crate::News::Key), and the terminal
    /// shows nothing of it by itself. It is for an editor, a game, or a question with a yes. Without a command there is
    /// nothing to take, which is [`NotPossible`](Refusal::NotPossible).
    fn take_keys(&mut self) -> Result<(), Refusal>;

    /// The answer is whole, and the terminal takes the next line.
    fn done(&mut self) -> Result<(), Refusal>;
}
