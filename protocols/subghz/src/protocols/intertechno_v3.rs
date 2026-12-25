// SPDX-License-Identifier: GPL-3.0-only

use super::{Deaf, Kind};

/// Nobody has written this one yet, so it hears nothing and cannot be sent.
#[derive(Debug)]
pub(crate) struct IntertechnoV3;

impl Kind for IntertechnoV3 {
    type Listener = Deaf;
    type Frame = ();
}
