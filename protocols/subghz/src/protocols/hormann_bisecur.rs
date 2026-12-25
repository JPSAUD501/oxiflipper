// SPDX-License-Identifier: GPL-3.0-only

use super::{Deaf, Kind};

/// Nobody has written this one yet, so it hears nothing and cannot be sent.
#[derive(Debug)]
pub(crate) struct HormannBiSecur;

impl Kind for HormannBiSecur {
    type Listener = Deaf;
    type Frame = ();
}
