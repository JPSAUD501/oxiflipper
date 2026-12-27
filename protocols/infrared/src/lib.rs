// SPDX-License-Identifier: GPL-3.0-only

//! What infrared remotes send: the codes of the protocols, heard and sent, and the `.ir` files that keep them.
//!
//! The lengths, the tolerances and the layout of the bits are those of Momentum (`lib/infrared/encoder_decoder`), so
//! that both firmwares send the same. We hear what it hears, and also two things that it misses: the codes of a held key
//! of SIRC20 or Pioneer with little silence between them, and the highest bit of a command of RC5X.

#![no_std]
#![forbid(unsafe_code)]

mod code;
mod decoder;
mod edit;
mod encoder;
mod file;
mod index;
mod protocol;
mod signal;

pub use decoder::{Decoder, Found, SILENCE};
pub use edit::{Edit, Editor};
pub use encoder::Encoder;
pub use file::{File, KINDS, SignalReader, model, name};
pub use index::{Code, Group, Index, Spot};
pub use protocol::{Message, Protocol};
pub use signal::{Playback, Raw, Signal};
