// SPDX-License-Identifier: GPL-3.0-only

//! The update of the simulated device. It checks a package with the code of the firmware, and only another number is new
//! after it: this device is a program of this computer, and stays the same one.

use std::collections::BTreeMap;

use oxiflipper_ports::Files;
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_ui::card_code;
use oxiflipper_update::Problem;

use super::apps::{names, read};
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
pub async fn name(files: &mut Files<'_>, path: &str) -> Result<String, ProblemCode> {
    let description = read(files, path).await.map_err(card_code)?;
    let description = String::from_utf8_lossy(&description);
    let name = description.lines().find_map(|line| line.strip_prefix("Info: "));
    name.map(|name| name.trim().into()).ok_or(ProblemCode::Invalid)
}

/// Gives the version that the device has from then on.
pub async fn install(files: &mut Files<'_>, path: &str) -> Result<String, Refused> {
    let (folder, _) = path.rsplit_once('/').unwrap_or_default();
    let failed = |error| Refused::Failed(card_code(error));
    let mut package = BTreeMap::new();
    for (name, _) in names(files, folder).await.map_err(failed)?.into_iter().filter(|(_, is_folder)| !is_folder) {
        let content = read(files, &format!("{folder}/{name}")).await.map_err(failed)?;
        package.insert(name, content);
    }
    let checked = check(&package).map_err(Refused::Problem)?;
    let name = checked.package.info.to_string();
    // Another firmware does not run here.
    name.strip_prefix(OURS).map(Into::into).ok_or(Refused::Failed(ProblemCode::Unsupported))
}

pub enum Refused {
    Problem(Problem),
    Failed(ProblemCode),
}
