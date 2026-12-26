// SPDX-License-Identifier: GPL-3.0-only

//! The codes of remotes below 1 GHz. The flash holds the protocols once, and every part of the area reaches them through
//! the port, so none of them brings its own.
//!
//! What they remember while they listen is a value. Whoever starts a job makes one beside the job, so it costs no RAM
//! while nobody uses it.

pub use oxiflipper_subghz::Engine as Codes;

/// What a job pays for it, so that a new protocol that needs far more is seen here and not when a job does not start.
const MOST_RAM: usize = 1_152;
const _: () = assert!(size_of::<Codes>() <= MOST_RAM, "the protocols remember too much for a job to hold them");
