// SPDX-License-Identifier: GPL-3.0-only

//! Screens as pictures that a person can open: for our documentation, and for whoever writes an app and has no Flipper at
//! hand.

#![forbid(unsafe_code)]

use std::{error::Error, path::Path};

use oxiflipper_design::{Fit, Frame, Turn};
use oxiflipper_kit::{App, Language};
use oxiflipper_stage::Stage;

mod sheet;

pub use sheet::{APART, DOT, EDGE, LIT, PAPER, Sheet, is_dark};

/// Draws every scene of an app, in both languages and in both ways to hold the device, with one picture for each. When
/// words of a scene cannot be read whole, the error says which, and the pictures are there to see it.
pub fn draw_app<A: App + 'static>(folder: &Path) -> Result<(), Box<dyn Error>> {
    let id = A::ABOUT.id;
    let mut cut = Vec::new();
    for (language, suffix) in [(Language::English, "en"), (Language::Portuguese, "pt-BR")] {
        for (turn, held, columns) in [(Turn::Landscape, "landscape", 4), (Turn::Portrait, "portrait", 8)] {
            let play = |scene| Stage::<A>::play(scene, language, turn).draw();
            let frames: Vec<Frame> = A::SCENES.iter().map(play).collect();
            let sheet = Sheet { scale: 3, columns, turn };
            sheet.save(&frames, &folder.join(format!("{id}.{held}.{suffix}.png")))?;
            for (scene, frame) in A::SCENES.iter().zip(&frames).filter(|(_, frame)| frame.fit() > Fit::Whole) {
                cut.push(format!("the words of {id}, {}, in {held}, {suffix} are {:?}", scene.name, frame.fit()));
            }
        }
    }
    if cut.is_empty() { Ok(()) } else { Err(cut.join("; ").into()) }
}
