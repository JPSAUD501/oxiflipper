// SPDX-License-Identifier: GPL-3.0-only

//! What moves inside the pieces, one row for each, from left to right.

use std::{error::Error, path::Path};

use oxiflipper_design::{Fit, Turn};
use oxiflipper_gallery::{GLIDES, MOMENTS};
use oxiflipper_pictures::Sheet;

use crate::gallery::check;

pub fn write(folder: &Path) -> Result<(), Box<dyn Error>> {
    for (turn, name) in [(Turn::Landscape, "landscape"), (Turn::Portrait, "portrait")] {
        let mut all = Vec::new();
        for glide in GLIDES {
            let frames = glide.frames(turn);
            for frame in &frames {
                check(&format!("{} in {name}, on its way", glide.name), frame, Fit::Shortened)?;
            }
            all.extend(frames);
        }
        Sheet { scale: 2, columns: MOMENTS, turn }.save(&all, &folder.join(format!("glides.{name}.png")))?;
    }
    Ok(())
}
