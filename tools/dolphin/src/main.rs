// SPDX-License-Identifier: GPL-3.0-only

//! Draws the dolphin of Oxiflipper wherever it moves: the theme of ours, as whoever makes a theme has one, and films of what
//! the one in the firmware does. Both have the body of `oxiflipper_design::dolphin::curves`, so it is the same everywhere.
//!
//!     cargo dolphin                          writes the theme into the repository
//!     cargo dolphin sheets FOLDER [NAME...]  writes sheets with all the pictures of each animation, to look at them
//!     cargo dolphin films FOLDER [NAME...]   writes each as a film at its true speed, as an animated PNG
//!     cargo dolphin moves FOLDER             writes a film and a sheet of each thing that the one in the firmware does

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
mod upright;

use std::{fs, io, path::Path};

use theme::{ACROSS, Animation, Film, Held};

const THEME: &str = "themes/Oxi";

fn main() -> io::Result<()> {
    let words: Vec<String> = std::env::args().skip(1).collect();
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    match words[..] {
        [] => {
            let (animations, upright) = drawn(&[]);
            for (film, held) in animations
                .iter()
                .map(|one| (&one.film, &ACROSS))
                .chain(upright.iter().map(|one| (&one.1, &upright::HELD)))
            {
                film.check(held).map_err(io::Error::other)?;
            }
            let theme = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").join(THEME);
            theme::save(&animations, &theme)?;
            upright.iter().try_for_each(|(name, film)| film.save(&theme.join("Anims").join(name).join("upright")))
        }
        ["sheets", folder, ref names @ ..] => look(folder, names, sheet::save),
        ["films", folder, ref names @ ..] => look(folder, names, sheet::save_film),
        ["moves", folder] => {
            fs::create_dir_all(folder)?;
            moves::save(Path::new(folder))
        }
        _ => Err(io::Error::other("cargo dolphin [sheets FOLDER [NAME...] | films FOLDER [NAME...] | moves FOLDER]")),
    }
}

fn look(folder: &str, names: &[&str], save: fn(&str, &Film, &Path) -> io::Result<()>) -> io::Result<()> {
    fs::create_dir_all(folder)?;
    let (animations, upright) = drawn(names);
    animations.iter().try_for_each(|one| save(one.name, &one.film, Path::new(folder)))?;
    upright.iter().try_for_each(|(name, film)| save(&format!("{name}.upright"), film, Path::new(folder)))
}

/// Those with these names, or all of them, and says how long each is and what is wrong with it.
fn drawn(names: &[&str]) -> (Vec<Animation>, Vec<(&'static str, Film)>) {
    let stories: Vec<_> = stories::all().filter(|story| names.is_empty() || names.contains(&story.name)).collect();
    let animations = stories::draw(&stories);
    let upright = upright::draw(|name| stories.iter().any(|story| story.name == name));
    animations.iter().for_each(|one| say(one.name, "", &one.film, &ACROSS));
    upright.iter().for_each(|(name, film)| say(name, "upright", film, &upright::HELD));
    (animations, upright)
}

fn say(name: &str, form: &str, film: &Film, held: &Held) {
    let (pictures, order) = film.pictures();
    let wrong = film.check(held).err().unwrap_or_default();
    println!("{name:12} {form:8} {:3} steps {:3} pictures {wrong}", order.len(), pictures.len());
}
