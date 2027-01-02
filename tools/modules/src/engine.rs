// SPDX-License-Identifier: GPL-3.0-only

//! The script engine on the card. Each piece of it is a program in `firmware/script/src/bin`.
//!
//! The library of the engine that is JavaScript comes with them. Each part of it is a file as those of the modules, with
//! code of the engine and not of the chip.

use std::{error::Error, fs, path::Path};

use oxiflipper_script_library::PARTS;

use crate::{
    Program, Workspace,
    parts::{ELSEWHERE, END, Linked, Part, START},
};

const PACKAGE: &str = "oxiflipper-firmware-script";
const FOLDER: &str = "firmware/script";

/// The pieces, and the library with what comes after the header of each of its files.
type Engine = (Vec<Linked>, Vec<(Part, Vec<u8>)>);

impl Workspace {
    pub(crate) fn engine(&self) -> Result<Engine, Box<dyn Error>> {
        let (folder, into) = (self.root.join(FOLDER), self.engine_folder());
        let link =
            |base: u32| self.link(PACKAGE, &folder.join("module.x"), &into, &[(START, base)], &["--features=borrows"]);
        let (here, elsewhere) = (link(0)?, link(ELSEWHERE)?);

        let mut names = Vec::new();
        for file in fs::read_dir(folder.join("src/bin"))? {
            let path = file?.path();
            names.push(path.file_stem().and_then(|name| name.to_str()).ok_or("a module has no name")?.to_owned());
        }
        names.sort();
        let mut linked = Vec::new();
        for name in names {
            let read = |folder: &Path, base| -> Result<_, Box<dyn Error>> {
                Ok(Program::read(&fs::read(folder.join(&name))?, &[base]).map_err(|why| format!("{name}: {why}"))?)
            };
            let (program, other) = (read(&here, 0)?, read(&elsewhere, ELSEWHERE)?);
            linked.push(Linked { path: here.join(&name), name, library: None, program, other });
        }
        let library = PARTS.iter().map(|(name, code)| {
            let part = Part { name: format!("{name}{END}"), image: code.len(), ..Part::default() };
            (part, code.to_vec())
        });
        Ok((linked, library.collect()))
    }
}
