// SPDX-License-Identifier: GPL-3.0-only

use core::future::ready;

use oxiflipper_hid::{Keyboard, Lamps, Mouse, Report, Slots};
use oxiflipper_ports::Gone;

/// What carries the reports of one turn.
pub trait Wire {
    /// Ends when a computer listens.
    fn here(&self) -> impl Future<Output = ()>;

    /// Ends when it does not listen any more.
    fn gone(&self) -> impl Future<Output = ()>;

    /// Whether the computer that does not listen any more only sleeps.
    fn is_asleep(&self) -> bool {
        false
    }

    /// Asks it to wake up. [`here`](Self::here) ends when it did.
    fn wake(&self) -> impl Future<Output = ()> {
        ready(())
    }

    /// Ends when the report is on its way, before any that comes later. An error only comes once [`gone`](Self::gone) is
    /// over too.
    fn send(&mut self, report: Report) -> impl Future<Output = Result<(), Gone>>;

    /// Ends when the computer took all that was sent, as far as the device can know.
    fn settle(&mut self) -> impl Future<Output = ()>;

    /// The lamps, once the computer says others than `known`. The first that it says are news, also when all are off.
    fn lamps(&self, known: Option<Lamps>) -> impl Future<Output = Lamps>;
}

/// Lets go of all that a computer may think is down. It does no harm where nothing is.
pub(crate) async fn let_go(wire: &mut impl Wire) -> Result<(), Gone> {
    wire.send(Report::Keyboard(Keyboard::default())).await?;
    wire.send(Report::Media(Slots::default())).await?;
    wire.send(Report::Mouse(Mouse::default())).await
}
