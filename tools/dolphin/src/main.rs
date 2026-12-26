// SPDX-License-Identifier: GPL-3.0-only

//! Draws the dolphin of Oxiflipper wherever it moves: the theme of ours, as whoever makes a theme has one, and the pieces
//! that the firmware has in it. Both come from one puppet, so it has the same body everywhere.
//!
//!     cargo dolphin                    writes both into the repository
//!     cargo dolphin sheets FOLDER      writes a sheet with all the pictures of each animation, to look at them

mod dolphin;
mod parts;
mod picture;
mod props;
mod sheet;
mod stories;
mod theme;

use std::{fs, io, path::Path};

const THEME: &str = "themes/Oxi";
const PARTS: &str = "crates/animations/src/ours/parts.rs";

fn main() -> io::Result<()> {
    let words: Vec<String> = std::env::args().skip(1).collect();
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    match words[..] {
        [] => {
            fs::write(root.join(PARTS), parts::code())?;
            theme::save(&stories::all(), &root.join(THEME))
        }
        ["sheets", folder] => {
            fs::create_dir_all(folder)?;
            stories::all().iter().try_for_each(|animation| sheet::save(animation, Path::new(folder)))
        }
        _ => Err(io::Error::other("cargo dolphin [sheets FOLDER]")),
    }
}
