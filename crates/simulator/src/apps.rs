// SPDX-License-Identifier: GPL-3.0-only

//! The external apps, each with all of its screens in one picture.

use std::{error::Error, path::Path};

use oxiflipper_apps::{Visit, each};
use oxiflipper_kit::App;
use oxiflipper_pictures::draw_app;

struct Pictures<'a> {
    folder: &'a Path,
    problems: Vec<String>,
}

/// Draws them all, and then says which did not go well.
pub fn write(folder: &Path) -> Result<(), Box<dyn Error>> {
    let mut pictures = Pictures { folder, problems: Vec::new() };
    each(&mut pictures);
    if pictures.problems.is_empty() { Ok(()) } else { Err(pictures.problems.join("; ").into()) }
}

impl Visit for Pictures<'_> {
    fn visit<A: App + 'static>(&mut self) {
        self.problems.extend(draw_app::<A>(self.folder).err().map(|error| error.to_string()));
    }
}
