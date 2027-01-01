// SPDX-License-Identifier: GPL-3.0-only

//! I2C on the header.

use core::{marker::PhantomData, pin::pin};

use super::{Chips, Done, Lacks, WithChips};
use crate::ports::wires::{Desk, TwoWires, work};

pub async fn drive(does: WithChips<'_>) -> Done {
    let desk = Desk::new();
    let room = pin!(None);
    let mut wires = TwoWires::new(&desk, room, work);
    let does = does(Chips { wires: &mut wires, longer: PhantomData }).ok_or(Lacks::Room)?;
    Ok(does.await)
}
