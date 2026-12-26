// SPDX-License-Identifier: GPL-3.0-only

//! The codes of remotes below 1 GHz: hearing them, reading them, making them and saying them.
//!
//! [`Codes`] is the port, and the rest is what goes through it. Both are in a crate of their own and not here, because the
//! protocols answer the port themselves, and a protocol never depends on the ports of the device.

pub use oxiflipper_codes::*;
