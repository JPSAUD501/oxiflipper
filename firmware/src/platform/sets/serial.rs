// SPDX-License-Identifier: GPL-3.0-only

//! A serial port of the header, for whoever listens to it or talks over it.

use super::{Done, Lacks, OnHeader, WithHeader};
use crate::ports::serial_ear::Ear;

pub async fn drive(does: WithHeader<'_>) -> Done {
    let mut ear = Ear::default();
    let does = does(OnHeader::Ear(&mut ear).into()).ok_or(Lacks::Room)?;
    Ok(does.await)
}
