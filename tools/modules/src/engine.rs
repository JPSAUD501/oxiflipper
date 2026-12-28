// SPDX-License-Identifier: GPL-3.0-only

//! The script engine on the card. Each piece of it is a program in `firmware/script/src/bin`.
//!
//! What the compiler calls by itself is not in them, because the firmware lends it. The `manifest` has the names of these
//! functions by their numbers, and `firmware/build.rs` makes the list of their addresses from that.
//!
//! The library of the engine that is JavaScript comes with them. Each part of it is a file as those of the modules, with
//! code of the engine and not of the chip.

use std::{collections::BTreeSet, error::Error, fs, path::Path};

use oxiflipper_script_library::PARTS;

use crate::{
    Program, Workspace,
    parts::{ELSEWHERE, END, Part, START},
};

const PACKAGE: &str = "oxiflipper-firmware-script";
const FOLDER: &str = "firmware/script";

/// Each piece with what comes after its header, and the names of what the firmware has to lend for them. What nobody calls
/// is not kept in flash for this.
type Engine = (Vec<(Part, Vec<u8>)>, BTreeSet<String>);

impl Workspace {
    pub(crate) fn engine(&self) -> Result<Engine, Box<dyn Error>> {
        let (folder, into) = (self.root.join(FOLDER), self.engine_folder());
        let link = |base: u32| self.link(PACKAGE, &folder.join("module.x"), &into, &[(START, base)], &[]);
        let (here, elsewhere) = (link(0)?, link(ELSEWHERE)?);

        let mut names = Vec::new();
        for file in fs::read_dir(folder.join("src/bin"))? {
            let path = file?.path();
            names.push(path.file_stem().and_then(|name| name.to_str()).ok_or("a module has no name")?.to_owned());
        }
        names.sort();
        let mut programs = Vec::new();
        for name in &names {
            let read = |folder: &Path, base| -> Result<_, Box<dyn Error>> {
                Ok(Program::read(&fs::read(folder.join(name))?, &[base]).map_err(|why| format!("{name}: {why}"))?)
            };
            programs.push((name, read(&here, 0)?, read(&elsewhere, ELSEWHERE)?));
        }
        let lent: BTreeSet<String> =
            programs.iter().flat_map(|(_, program, _)| program.lent()).map(str::to_owned).collect();
        let mut made = Vec::new();
        for (name, mut program, mut other) in programs {
            program.number(&lent)?;
            other.number(&lent)?;
            made.push(Part::of(name, here.join(name), &program, &other).map_err(|why| format!("{name}: {why}"))?);
        }
        made.extend(PARTS.iter().map(|(name, code)| {
            let part = Part { name: format!("{name}{END}"), image: code.len(), ..Part::default() };
            (part, code.to_vec())
        }));
        Ok((made, lent))
    }
}
