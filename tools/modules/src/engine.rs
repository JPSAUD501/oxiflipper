// SPDX-License-Identifier: GPL-3.0-only

//! The script engine on the card. Each piece of it is a file in `firmware/script/src/bin`, and is compiled into a static
//! library of its own, so that nothing of it is there for another one.
//!
//! The library of the engine that is JavaScript comes with them. Each part of it is a file as those of the modules, with
//! code of the engine and not of the chip.

use std::{error::Error, ffi::OsStr, fs, path::PathBuf};

use oxiflipper_script_library::PARTS;

use crate::{
    TARGET, Workspace,
    parts::{END, Library, Linked, Part},
    run,
};

const PACKAGE: &str = "oxiflipper-firmware-script";
const PIECES: &str = "firmware/script/src/bin";
pub(crate) const SCRIPT: &str = include_str!("../../../firmware/script/module.x");

/// The pieces, and the library with what comes after the header of each of its files.
type Engine = (Vec<Linked>, Vec<(Part, Vec<u8>)>);

/// The file with the code of this piece.
pub(crate) fn library(piece: &str) -> String {
    format!("lib{piece}.a")
}

impl Workspace {
    /// Where the libraries of the pieces are.
    pub(crate) fn engine_libraries(&self) -> PathBuf {
        self.engine_folder().join(TARGET).join("release/examples")
    }

    pub(crate) fn engine(&self) -> Result<Engine, Box<dyn Error>> {
        // What it has in common with the firmware is compiled for both at once.
        let mut build = self.build(PACKAGE);
        build.env("CARGO_BUILD_BUILD_DIR", self.root.join("target")).args(["--examples", "--features=borrows"]);
        run(build.arg("--target-dir").arg(self.engine_folder()))?;

        let mut pieces = Vec::new();
        for file in fs::read_dir(self.root.join(PIECES))? {
            let path = file?.path();
            let name = path.file_stem().and_then(OsStr::to_str).ok_or("a module has no name")?.to_owned();
            let file = self.engine_libraries().join(library(&name));
            pieces.push((name, Library { file, script: SCRIPT }));
        }
        pieces.sort_by(|(one, _), (other, _)| one.cmp(other));
        let library = PARTS.iter().map(|(name, code)| {
            let part = Part { name: format!("{name}{END}"), image: code.len(), ..Part::default() };
            (part, code.to_vec())
        });
        Ok((self.link_all(&pieces)?, library.collect()))
    }
}
