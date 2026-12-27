// SPDX-License-Identifier: GPL-3.0-only

//! Draws the dolphin of Oxiflipper wherever it moves: the theme of ours, as whoever makes a theme has one, and films of what
//! the one in the firmware does. Both have the body of `oxiflipper_design::dolphin::curves`, so it is the same everywhere.
//!
//!     cargo dolphin                          writes the theme into the repository
//!     cargo dolphin sheets FOLDER [NAME...]  writes sheets with all the pictures of each animation, to look at them
//!     cargo dolphin films FOLDER [NAME...]   writes each as a film at its true speed, as an animated PNG
//!     cargo dolphin moves FOLDER [NAME...]   writes a film and a sheet of what the one in the firmware does

mod dolphin;
mod motion;
mod moves;
mod picture;
mod props;
mod sheet;
mod stage;
mod stories;
mod theme;
mod things;

use std::{fs, io, path::Path};

use theme::Animation;

const THEME: &str = "themes/Oxi";

fn main() -> io::Result<()> {
    let words: Vec<String> = std::env::args().skip(1).collect();
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    match words[..] {
        [] => {
            let animations = drawn(&[]);
            animations.iter().try_for_each(Animation::check).map_err(io::Error::other)?;
            theme::save(&animations, &root.join(THEME))
        }
        ["sheets", folder, ref names @ ..] => look(folder, names, sheet::save),
        ["films", folder, ref names @ ..] => look(folder, names, sheet::save_film),
        ["moves", folder, ref names @ ..] => {
            fs::create_dir_all(folder)?;
            moves::save(Path::new(folder), names)
        }
        _ => Err(io::Error::other("cargo dolphin [sheets | films | moves] FOLDER [NAME...]")),
    }
}

fn look(folder: &str, names: &[&str], save: fn(&Animation, &Path) -> io::Result<()>) -> io::Result<()> {
    fs::create_dir_all(folder)?;
    drawn(names).iter().try_for_each(|animation| save(animation, Path::new(folder)))
}

/// Those with these names, or all of them, and says how long each is and what is wrong with it.
fn drawn(names: &[&str]) -> Vec<Animation> {
    let stories: Vec<_> = stories::all().filter(|story| names.is_empty() || names.contains(&story.name)).collect();
    let animations = stories::draw(&stories);
    for animation in &animations {
        let (pictures, order) = animation.pictures();
        let wrong = animation.check().err().unwrap_or_default();
        println!("{:12} {:3} steps {:3} pictures {wrong}", animation.name, order.len(), pictures.len());
    }
    animations
}
