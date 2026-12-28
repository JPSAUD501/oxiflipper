// SPDX-License-Identifier: GPL-3.0-only

//! The parts of the device as the area Diagnostics tests them, over the same drivers that everybody else uses. Whoever runs
//! its works takes each part from its one owner first, and `jobs/diagnostics.rs` says which work needs which.
//!
//! None of these ports waits, so what takes a while is in a `tend`, which goes on beside the job.

pub mod air;
pub mod bluetooth;
pub mod body;
pub mod cable;
pub mod coil;
pub mod inside;
mod nothing;

use embassy_time::{Duration, with_timeout};
use oxiflipper_ports::bench::{Holder, Refused};

#[allow(unused_imports, reason = "an example has no job")]
pub use nothing::Nothing;

use crate::turns::{Rest, Turn, Turns};

/// By this name others hear of it when they want the same part.
pub const NAME: &str = "Diagnostics";

/// Who has a part for a moment, such as the feedback of a key, is done by then. Whoever still has it is told to the person.
const PATIENCE: Duration = Duration::from_millis(500);

/// The part, or who has it.
pub async fn take<T: Rest>(turns: &Turns<T>) -> Result<Turn<'_, T>, Refused> {
    let taken = with_timeout(PATIENCE, turns.take()).await;
    let turn = taken.map_err(|_| Refused::Busy(Holder::of(turns.who())))?;
    turn.is_for(NAME);
    Ok(turn)
}
