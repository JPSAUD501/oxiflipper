// SPDX-License-Identifier: GPL-3.0-only

//! Lays out what the firmware brings for the card, where both firmwares look for it: the universal remotes, with an index
//! beside each one, the lists of names that NFC and 125 kHz read, and recordings, a tag and settings as examples.
//!
//!     cargo libraries                  in `target/card`
//!     cargo libraries FOLDER           in this folder
//!     cargo libraries tidy [FOLDER]    first takes out of the libraries here the signals that they have twice
//!
//! `cargo bundle --files` then takes that folder with it, for the root of the card.

use std::{
    env,
    error::Error,
    fs,
    path::{Path, PathBuf},
};

use oxiflipper_libraries::{LIBRARIES, Repeat, card, tidy};

fn main() -> Result<(), Box<dyn Error>> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2).ok_or("it is not in tools/libraries")?;
    let words: Vec<_> = env::args_os().skip(1).collect();
    let (is_tidying, rest) = match &words[..] {
        [first, rest @ ..] if first == "tidy" => (true, rest),
        rest => (false, rest),
    };
    let to = match rest {
        [] => root.join("target/card"),
        [folder] => PathBuf::from(folder),
        _ => return Err("cargo libraries [tidy] [FOLDER]".into()),
    };
    if is_tidying {
        tidy_all(&root.join(LIBRARIES))?;
    }
    for (path, bytes) in card(root)? {
        println!("{path:45} {:7}", bytes.len());
        let path = to.join(path);
        fs::create_dir_all(path.parent().ok_or("a file is in no folder")?)?;
        fs::write(path, bytes)?;
    }
    println!("{}", to.display());
    Ok(())
}

fn tidy_all(folder: &Path) -> Result<(), Box<dyn Error>> {
    let mut files = fs::read_dir(folder)?.map(|entry| Ok(entry?.path())).collect::<Result<Vec<_>, std::io::Error>>()?;
    files.retain(|path| path.extension().is_some_and(|kind| kind == "ir"));
    files.sort();
    for path in files {
        let name = path.file_name().and_then(|name| name.to_str()).ok_or("a name is not a text")?;
        let (tidied, repeats) = tidy(name, &fs::read(&path)?).map_err(|flaw| format!("{name}, {flaw}"))?;
        for Repeat { line, name: signal, model, first } in &repeats {
            let model = model.as_deref().unwrap_or("a device without a name");
            println!("{name}, line {line}: took out {signal} of {model}, which is on line {first} already");
        }
        if !repeats.is_empty() {
            fs::write(&path, &tidied)?;
        }
    }
    Ok(())
}
