// SPDX-License-Identifier: GPL-3.0-only

use crate::{Lasts, Refusal, infrared::Signal};

/// The infrared light and its eye. The app and the person have nothing to say about where it goes out: the light of the
/// device, or the one on a module that the person chose in the settings.
///
/// While it sends it hears nothing. When it listened before, it goes on with that afterwards.
pub trait Infrared {
    /// Sends the button of a remote, or the marks and pauses of a [`Raw`](crate::infrared::Raw). It
    /// [`Sends`](crate::Nature::Sends).
    fn send(&mut self, signal: Signal<'_>, lasts: Lasts) -> Result<(), Refusal>;

    /// From now on the buttons of remotes come as [`News::Infrared`](crate::News::Infrared), and what no protocol knows as
    /// a [`Raw`](crate::infrared::Raw). It [`Listens`](crate::Nature::Listens).
    fn listen(&mut self) -> Result<(), Refusal>;

    /// The same with all that the eye sees, as [`News::Pulses`](crate::News::Pulses), and nothing made of it. When nothing
    /// comes for `silence` microseconds it says [`News::Silence`](crate::News::Silence).
    fn listen_raw(&mut self, silence: u32) -> Result<(), Refusal>;
}
