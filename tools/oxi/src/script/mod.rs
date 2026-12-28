// SPDX-License-Identifier: GPL-3.0-only

//! What somebody who writes a script does with it: begin one, and send it to a Flipper and run it there in one go.

mod new;
mod start;

use clap::{ArgMatches, Command};
use oxiflipper_client::{Device, Error, oxi::problem::Code};

pub fn commands() -> Vec<Command> {
    vec![new::command(), start::command()]
}

/// Does one of [`commands`], or gives nothing for any other. A code says that what was asked came to an end that is not
/// good, and that it was told already.
pub fn obey(
    action: &str,
    typed: &ArgMatches,
    device: impl Fn() -> Result<Device, Error>,
    is_json: bool,
) -> Option<Result<Option<Code>, Error>> {
    Some(match action {
        "new" => new::make(typed, is_json).map(|()| None),
        "start" => start::start(typed, device, is_json),
        _ => return None,
    })
}
