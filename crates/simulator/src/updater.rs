// SPDX-License-Identifier: GPL-3.0-only

//! What the updater shows, which runs without the shell and the areas.

use std::{error::Error, path::Path};

use oxiflipper_design::{Fit, Frame, Turn};
use oxiflipper_kit::Language;
use oxiflipper_update::{Problem, Reason, Shown, Step, Viewer};

use crate::{gallery, sheet::Sheet};

const SHOWN: [(&str, Shown); 5] = [
    ("installing", Shown::Going(76)),
    ("no-card", Shown::NoCard),
    ("failed-memory", failed(Step::Write.problem(Reason::NotWritten).at(52))),
    ("failed-card", failed(Step::Write.problem(Reason::CardRead).at(100))),
    ("failed-package", failed(Step::Check.problem(Reason::Damaged))),
];

const fn failed(problem: Problem) -> Shown {
    Shown::Failed(problem)
}

pub fn write(folder: &Path) -> Result<(), Box<dyn Error>> {
    for (language, suffix) in [(Language::English, "en"), (Language::Portuguese, "pt-BR")] {
        for (turn, held) in [(Turn::Landscape, "landscape"), (Turn::Portrait, "portrait")] {
            for (name, shown) in SHOWN {
                let mut frame = Frame::new();
                shown.draw(Viewer { language, turn }, &mut frame);
                let name = format!("updater-{name}.{held}.{suffix}");
                gallery::check(&name, &frame, Fit::Whole)?;
                Sheet { scale: 4, columns: 1, turn }.save(&[frame], &folder.join(format!("{name}.png")))?;
            }
        }
    }
    Ok(())
}
