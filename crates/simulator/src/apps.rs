// SPDX-License-Identifier: GPL-3.0-only

//! The external apps, each with all of its screens in one picture.

use std::{error::Error, path::Path};

use oxiflipper_apps::{Visit, each};
use oxiflipper_design::{Fit, Frame, Turn};
use oxiflipper_kit::{App, Language};
use oxiflipper_stage::Stage;

use crate::{gallery, sheet::Sheet};

struct Pictures<'a> {
    folder: &'a Path,
    result: Result<(), Box<dyn Error>>,
    /// The screens with words that cannot be read.
    problems: Vec<String>,
}

/// Draws them all, and then refuses those with words that cannot be read.
pub fn write(folder: &Path) -> Result<(), Box<dyn Error>> {
    let mut pictures = Pictures { folder, result: Ok(()), problems: Vec::new() };
    each(&mut pictures);
    pictures.result?;
    if pictures.problems.is_empty() { Ok(()) } else { Err(pictures.problems.join("; ").into()) }
}

impl Visit for Pictures<'_> {
    fn visit<A: App + 'static>(&mut self) {
        if self.result.is_ok() {
            self.result = self.draw::<A>();
        }
    }
}

impl Pictures<'_> {
    fn draw<A: App + 'static>(&mut self) -> Result<(), Box<dyn Error>> {
        let id = A::ABOUT.id;
        for (language, suffix) in [(Language::English, "en"), (Language::Portuguese, "pt-BR")] {
            for (turn, held, columns) in [(Turn::Landscape, "landscape", 4), (Turn::Portrait, "portrait", 8)] {
                let play = |scene| Stage::<A>::play(scene, language, turn).draw();
                let frames: Vec<Frame> = A::SCENES.iter().map(play).collect();
                let sheet = Sheet { scale: 3, columns, turn };
                sheet.save(&frames, &self.folder.join(format!("{id}.{held}.{suffix}.png")))?;
                for (scene, frame) in A::SCENES.iter().zip(&frames) {
                    let name = format!("{id}, {}, in {held}, {suffix}", scene.name);
                    let result = gallery::check(&name, frame, Fit::Whole);
                    self.problems.extend(result.err().map(|error| error.to_string()));
                }
            }
        }
        Ok(())
    }
}
