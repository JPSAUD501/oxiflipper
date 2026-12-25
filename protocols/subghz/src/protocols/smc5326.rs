// SPDX-License-Identifier: GPL-3.0-only

use super::{Deaf, Kind};

/// Nobody has written this one yet, so it hears nothing and cannot be sent.
#[derive(Debug)]
pub(crate) struct Smc5326;

impl Kind for Smc5326 {
    type Listener = Deaf;
    type Frame = ();
}
