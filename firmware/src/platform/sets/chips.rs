// SPDX-License-Identifier: GPL-3.0-only

//! I2C on the header.

use super::{Done, Lacks, OnHeader, WithHeader};
use crate::ports::wires::TwoWires;

pub async fn drive(does: WithHeader<'_>) -> Done {
    let mut wires = TwoWires::default();
    let does = does(OnHeader::Wires(&mut wires).into()).ok_or(Lacks::Room)?;
    Ok(does.await)
}
