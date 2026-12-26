// SPDX-License-Identifier: GPL-3.0-only

//! Lays out the universal remotes as they are on the card, where both firmwares look for them, with an index beside
//! each one. The remote that comes as an example goes where a person keeps theirs.
//!
//!     cargo libraries             in `target/card`
//!     cargo libraries FOLDER      in this folder
//!
//! `cargo bundle --files` then takes that folder with it, for the root of the card.

use std::{
    env,
    error::Error,
    fs,
    path::{Path, PathBuf},
};

use oxiflipper_infrared::Index;

/// Where Momentum has them too.
const ON_CARD: &str = "infrared/assets";
const EXAMPLE: &str = "Samsung.ir";

fn main() -> Result<(), Box<dyn Error>> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2).ok_or("it is not in tools/libraries")?;
    let card = match &env::args_os().skip(1).collect::<Vec<_>>()[..] {
        [] => root.join("target/card"),
        [folder] => PathBuf::from(folder),
        _ => return Err("cargo libraries [FOLDER]".into()),
    };
    let to = card.join(ON_CARD);
    fs::create_dir_all(&to)?;

    let from = root.join("protocols/infrared/libraries");
    let mut files = fs::read_dir(&from)?.map(|entry| Ok(entry?.path())).collect::<Result<Vec<_>, std::io::Error>>()?;
    files.retain(|path| path.extension().is_some_and(|kind| kind == "ir"));
    files.sort();
    for path in files {
        let name = path.file_name().and_then(|name| name.to_str()).ok_or("a name is not a text")?;
        let library = fs::read(&path)?;
        let index = oxiflipper_libraries::index(&library).map_err(|flaw| format!("{name}, {flaw}"))?;
        println!("{name:20} {:7} {:6}", library.len(), index.len());
        // The index is never older than its library. If it is, somebody changed that.
        fs::write(to.join(name), library)?;
        fs::write(to.join(format!("{name}{}", Index::TYPE)), index)?;
    }
    fs::copy(from.join("remotes").join(EXAMPLE), card.join("infrared").join(EXAMPLE))?;
    println!("{}", card.display());
    Ok(())
}
