// SPDX-License-Identifier: GPL-3.0-only

//! The update of the simulated device. It checks a package with the code of the firmware, and only another number is new
//! after it: this device is a program of this computer, and stays the same one.

use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_update::Problem;

use super::card::Card;
use crate::update::check;

/// How the names of our packages begin.
const OURS: &str = "Oxiflipper ";

/// How the last one went.
#[derive(Clone)]
pub struct Last {
    pub to: String,
    pub from: String,
}

/// What a package on the card says that it is, for the question to the person.
pub fn name(card: &Card, path: &str) -> Result<String, ProblemCode> {
    let description = card.read(path).map_err(|_| ProblemCode::NotFound)?;
    let description = String::from_utf8_lossy(description);
    let name = description.lines().find_map(|line| line.strip_prefix("Info: "));
    name.map(|name| name.trim().into()).ok_or(ProblemCode::Invalid)
}

/// Gives the version that the device has from then on.
pub fn install(card: &Card, path: &str) -> Result<String, Refused> {
    let (folder, _) = path.rsplit_once('/').unwrap_or_default();
    let files = card.files_in(folder).map(|(name, content)| (name.to_owned(), content.to_vec())).collect();
    let checked = check(&files).map_err(Refused::Problem)?;
    let name = checked.package.info.to_string();
    // Another firmware does not run here.
    name.strip_prefix(OURS).map(Into::into).ok_or(Refused::OtherFirmware)
}

pub enum Refused {
    Problem(Problem),
    OtherFirmware,
}
