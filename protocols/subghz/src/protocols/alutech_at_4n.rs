// SPDX-License-Identifier: GPL-3.0-only

use super::{Deaf, Kind};

/// Nobody has written this one yet, so it hears nothing and cannot be sent.
#[derive(Debug)]
pub(crate) struct AlutechAt4n;

impl Kind for AlutechAt4n {
    type Listener = Deaf;
    type Frame = ();
}
