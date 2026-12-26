// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_files::{Error, Fault, Value};

/// A line of ours, `Dark: keep`, for a person who has a dark display: these pictures stay as they are, and all else is
/// turned over. In a `meta.txt` it is for one animation, and in a `manifest.txt`, before the first name, for all of them.
/// Another firmware reads past it.
pub(crate) const DARK: &str = "Dark";

pub(crate) fn stays(value: Value<'_>) -> Result<bool, Error> {
    if value.text()? == "keep" { Ok(true) } else { Err(value.error(Fault::Unknown)) }
}
