// SPDX-License-Identifier: GPL-3.0-only

use core::task::{Context, Poll};

use oxiflipper_hid::{Lamps, Report};
use oxiflipper_ports::Gone;

/// What carries the reports of one turn. Whoever asks is woken when the answer may be another one.
pub trait Wire {
    /// Whether a computer listens.
    fn is_here(&mut self, cx: &mut Context<'_>) -> bool;

    /// Whether the computer that does not listen any more only sleeps.
    fn is_asleep(&self) -> bool {
        false
    }

    /// Asks it to wake up. Then it [is here](Self::is_here), some time later.
    fn wake(&self) {}

    /// Ready when the report is on its way, before any that comes later. It is asked with the same one until then, or
    /// until the computer is gone.
    fn poll_send(&mut self, cx: &mut Context<'_>, report: Report) -> Poll<Result<(), Gone>>;

    /// Ready when the computer took all that was sent, as far as the device can know.
    fn poll_settle(&mut self, cx: &mut Context<'_>) -> Poll<()>;

    /// The lamps, as the computer said them last. None is that it said nothing since it came.
    fn lamps(&mut self, cx: &mut Context<'_>) -> Option<Lamps>;
}
