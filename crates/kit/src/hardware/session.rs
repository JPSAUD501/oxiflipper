// SPDX-License-Identifier: GPL-3.0-only

use crate::Refusal;

/// The remote control of the device, over a wire or a radio that the app has: a module on the pins, or a radio with a
/// protocol of its own. It is the same link as by the cable and by Bluetooth, and the app only carries its bytes, in the
/// order in which they come.
///
/// A program that comes this way is as unknown as any other. The device asks the person whether it may, on a screen of the
/// firmware, whatever the app says, and whoever the person paired before is not let in for that.
///
/// There is one at a time. It [`Serves`](crate::Nature::Serves), so a key begins it. The app ends it with
/// [`stop`](crate::Hardware::stop) of [`Part::Session`](crate::Part::Session), and
/// [`News::Ended`](crate::News::Ended) comes when the program or the lock did.
pub trait Session {
    fn open(&mut self) -> Result<(), Refusal>;

    /// Gives what came from the program, and says how many bytes of it were taken. The rest is given again after a
    /// [`News::Room`](crate::News::Room).
    fn feed(&mut self, bytes: &[u8]) -> Result<usize, Refusal>;

    /// Takes what goes to the program, as much as `into` has room for, and says how much that is. Nothing is left when it is
    /// less, and then [`News::Waiting`](crate::News::Waiting) says when there is something again.
    fn take(&mut self, into: &mut [u8]) -> Result<usize, Refusal>;
}
