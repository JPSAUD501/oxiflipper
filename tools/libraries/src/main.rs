// SPDX-License-Identifier: GPL-3.0-only

//! Lays out what the firmware brings for the card, where both firmwares look for it: the universal remotes, with an index
//! beside each one, a remote as an example, the samples of the files that a person may write for Sub-GHz, and the
//! recordings that open the charging port of a car.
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

use oxiflipper_infrared::Index;
use oxiflipper_libraries::Repeat;

/// Where Momentum has them too.
const ON_CARD: &str = "infrared/assets";
const EXAMPLE: &str = "Samsung.ir";
/// Folders of the protocols, and where their files go.
const FOR_SUBGHZ: [(&str, &str); 2] = [("samples", "subghz/assets"), ("tesla", "subghz/Tesla")];
const NOTICE: &str = "NOTICE";

fn main() -> Result<(), Box<dyn Error>> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2).ok_or("it is not in tools/libraries")?;
    let words: Vec<_> = env::args_os().skip(1).collect();
    let (is_tidying, rest) = match &words[..] {
        [first, rest @ ..] if first == "tidy" => (true, rest),
        rest => (false, rest),
    };
    let card = match rest {
        [] => root.join("target/card"),
        [folder] => PathBuf::from(folder),
        _ => return Err("cargo libraries [tidy] [FOLDER]".into()),
    };
    let to = card.join(ON_CARD);
    fs::create_dir_all(&to)?;

    let from = root.join("protocols/infrared/libraries");
    let mut files = fs::read_dir(&from)?.map(|entry| Ok(entry?.path())).collect::<Result<Vec<_>, std::io::Error>>()?;
    files.retain(|path| path.extension().is_some_and(|kind| kind == "ir"));
    files.sort();
    for path in files {
        let name = path.file_name().and_then(|name| name.to_str()).ok_or("a name is not a text")?;
        let mut library = fs::read(&path)?;
        let explain = |flaw| format!("{name}, {flaw}");
        if is_tidying {
            let (tidied, repeats) = oxiflipper_libraries::tidy(name, &library).map_err(explain)?;
            for Repeat { line, name: signal, model, first } in &repeats {
                let model = model.as_deref().unwrap_or("a device without a name");
                println!("{name}, line {line}: took out {signal} of {model}, which is on line {first} already");
            }
            if !repeats.is_empty() {
                fs::write(&path, &tidied)?;
                library = tidied;
            }
        }
        let index = oxiflipper_libraries::index(&library).map_err(explain)?;
        println!("{name:20} {:7} {:6}", library.len(), index.len());
        // The index is never older than its library. If it is, somebody changed that.
        fs::write(to.join(name), library)?;
        fs::write(to.join(format!("{name}{}", Index::TYPE)), index)?;
    }
    fs::copy(from.join("remotes").join(EXAMPLE), card.join("infrared").join(EXAMPLE))?;

    for (folder, to) in FOR_SUBGHZ {
        let to = card.join(to);
        fs::create_dir_all(&to)?;
        for file in fs::read_dir(root.join("protocols/subghz").join(folder))? {
            let file = file?;
            if file.file_name() != NOTICE {
                fs::copy(file.path(), to.join(file.file_name()))?;
            }
        }
    }
    println!("{}", card.display());
    Ok(())
}
