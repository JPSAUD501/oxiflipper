// SPDX-License-Identifier: GPL-3.0-only

use super::{Deaf, Kind};

/// Nobody has written this one yet, so it hears nothing and cannot be sent.
#[derive(Debug)]
pub(crate) struct KingGatesStylo4k;

impl Kind for KingGatesStylo4k {
    type Listener = Deaf;
    type Frame = ();
}
