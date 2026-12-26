// SPDX-License-Identifier: GPL-3.0-only

//! Draws our dolphin, and writes it to where it lives.
//!
//!     cargo dolphin                          writes the pieces of the firmware and a small sheet of each animation into
//!                                            the repository, and the theme for the card to `target/themes`
//!     cargo dolphin momentum FOLDER          writes the theme there as Momentum has them, for a Flipper that runs it
//!     cargo dolphin sheets FOLDER [NAME...]  writes sheets with all the pictures of each animation, to look at them
//!     cargo dolphin films FOLDER [NAME...]   writes each as a film at its true speed, as an animated PNG

use std::{collections::BTreeMap, fs, io, path::Path};

use oxiflipper_dolphin::{
    draw, parts, sheet,
    theme::{Animation, Form, NAME, files},
};

const PARTS: &str = "crates/animations/src/ours/parts.rs";
const SHEETS: &str = "docs/design/dolphin";
const THEMES: &str = "target/themes";

fn main() -> io::Result<()> {
    let words: Vec<String> = std::env::args().skip(1).collect();
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    match words[..] {
        [] => {
            let animations = drawn(&[]);
            let theme = files(&animations, Form::Films).map_err(io::Error::other)?;
            fs::write(root.join(PARTS), parts::code())?;
            let sheets =
                animations.iter().map(|animation| Ok((format!("{}.png", animation.name), sheet::small(animation)?)));
            save(&root.join(SHEETS), &sheets.collect::<io::Result<_>>()?)?;
            save(&root.join(THEMES).join(NAME), &theme)
        }
        ["momentum", folder] => {
            let theme = files(&drawn(&[]), Form::Folders).map_err(io::Error::other)?;
            save(&Path::new(folder).join(NAME), &theme)
        }
        ["sheets", folder, ref names @ ..] => look(folder, names, sheet::save),
        ["films", folder, ref names @ ..] => look(folder, names, sheet::save_film),
        _ => {
            Err(io::Error::other("cargo dolphin [momentum FOLDER | sheets FOLDER [NAME...] | films FOLDER [NAME...]]"))
        }
    }
}

/// Writes these files to a folder of this program alone, in the place of all that is there.
fn save(folder: &Path, files: &BTreeMap<String, Vec<u8>>) -> io::Result<()> {
    if folder.exists() {
        fs::remove_dir_all(folder)?;
    }
    for (path, bytes) in files {
        let path = folder.join(path);
        path.parent().map_or(Ok(()), fs::create_dir_all)?;
        fs::write(path, bytes)?;
    }
    let bytes: usize = files.values().map(Vec::len).sum();
    println!("{} files, {} KB: {}", files.len(), bytes.div_ceil(1024), folder.display());
    Ok(())
}

fn look(folder: &str, names: &[&str], save: fn(&Animation, &Path) -> io::Result<()>) -> io::Result<()> {
    fs::create_dir_all(folder)?;
    drawn(names).iter().try_for_each(|animation| save(animation, Path::new(folder)))
}

/// Says how long each is, and what is wrong with it.
fn drawn(names: &[&str]) -> Vec<Animation> {
    let animations = draw(names);
    for animation in &animations {
        let (pictures, order) = animation.pictures();
        let wrong = animation.check().err().unwrap_or_default();
        println!("{:12} {:3} steps {:3} pictures {wrong}", animation.name, order.len(), pictures.len());
    }
    animations
}
