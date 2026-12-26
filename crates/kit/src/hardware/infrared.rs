// SPDX-License-Identifier: GPL-3.0-only

use crate::{Lasts, Refusal, infrared::Signal, signal::Carrier};

/// The infrared light and its eye. An app has nothing to say about where it goes out: the light of the device, or the one
/// on a module that the person chose in the settings.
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

    /// Sends a signal that the app makes while it goes out, piece by piece, with [`App::pulses`](crate::App::pulses). It is
    /// for one that has no end, or is longer than a [`Raw`](crate::infrared::Raw). The app ends it, and with
    /// [`Lasts::WhileHeld`] so does the key as it comes up. The carrier is from 10 kHz to 1 MHz. It
    /// [`Sends`](crate::Nature::Sends).
    fn send_made(&mut self, carrier: Carrier, lasts: Lasts) -> Result<(), Refusal>;
}
