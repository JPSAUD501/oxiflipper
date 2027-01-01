// SPDX-License-Identifier: GPL-3.0-only

//! I2C on the header.

use core::{marker::PhantomData, pin::pin};

use super::{Done, Header, Lacks, OnHeader, WithHeader};
use crate::ports::wires::{Desk, TwoWires, work};

pub async fn drive(does: WithHeader<'_>) -> Done {
    let desk = Desk::new();
    let room = pin!(None);
    let mut wires = TwoWires::new(&desk, room, work);
    let does = does(Header { driver: OnHeader::Wires(&mut wires), longer: PhantomData }).ok_or(Lacks::Room)?;
    Ok(does.await)
}
