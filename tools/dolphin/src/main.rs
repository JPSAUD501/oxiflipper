// SPDX-License-Identifier: GPL-3.0-only

//! Draws the dolphin of Oxiflipper wherever it moves: the theme of ours, as whoever makes a theme has one, and films of what
//! the one in the firmware does. Both have the body of `oxiflipper_design::dolphin::curves`, so it is the same everywhere.
//!
//!     cargo dolphin                    writes the theme into the repository
//!     cargo dolphin sheets FOLDER      writes a sheet with all the pictures of each animation, to look at them
//!     cargo dolphin moves FOLDER       writes a film and a sheet of each thing that the one in the firmware does

mod dolphin;
mod moves;
mod picture;
mod props;
mod sheet;
mod stories;
mod theme;
mod upright;

use std::{fs, io, path::Path};

const THEME: &str = "themes/Oxi";

fn main() -> io::Result<()> {
    let words: Vec<String> = std::env::args().skip(1).collect();
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    match words[..] {
        [] => {
            theme::save(&stories::all(), &root.join(THEME))?;
            upright::save(&upright::all(), &root.join(THEME))
        }
        ["sheets", folder] => {
            fs::create_dir_all(folder)?;
            let folder = Path::new(folder);
            for animation in stories::all() {
                sheet::save(&folder.join(format!("{}.png", animation.name)), &animation.passive, &animation.active)?;
            }
            upright::all().iter().try_for_each(|film| {
                sheet::save(&folder.join(format!("{}.upright.png", film.name)), &film.passive, &film.active)
            })
        }
        ["moves", folder] => {
            fs::create_dir_all(folder)?;
            moves::save(Path::new(folder))
        }
        _ => Err(io::Error::other("cargo dolphin [sheets FOLDER | moves FOLDER]")),
    }
}
