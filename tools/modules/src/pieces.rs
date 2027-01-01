// SPDX-License-Identifier: GPL-3.0-only

//! The pieces of a firmware: code of it that is on the card and not in its flash. `cargo firmware` cuts them out and leaves
//! them in a folder beside the program, for everybody who takes that program somewhere. See docs/architecture/pieces.md.

use std::{
    collections::BTreeMap,
    error::Error,
    ffi::OsString,
    fs, io,
    path::{Path, PathBuf},
};

use object::{Object, ObjectSection, ObjectSymbol};
use oxiflipper_modules::{Build, HEADER, origin};

use crate::{Linker, Program, START, Workspace};

/// How the file of a piece ends, and that of nothing else.
pub const PIECE: &str = ".piece";
/// How the firmware calls the number that it has in common with all of its pieces.
pub const PIECES_BUILD: &str = "pieces.build";

const SCRIPT: &str = include_str!("../piece.x");
/// The program as one object, in which everything that the firmware has is only an address.
const OBJECT: &str = "beside.o";
/// What the compiler calls by itself, in the order of the linker.
const LIBRARIES: &str = "libraries";
/// What each of them takes, for who made them.
const TABLE: &str = "table.md";

/// All that was cut out of one program.
pub struct Pieces {
    folder: PathBuf,
}

impl Pieces {
    /// Those of this program, which are beside it. It may have none.
    pub fn of(program: &Path) -> Self {
        let mut folder = OsString::from(program);
        folder.push(".pieces");
        Self { folder: folder.into() }
    }

    /// Those in this folder.
    pub fn at(folder: PathBuf) -> Self {
        Self { folder }
    }

    pub fn folder(&self) -> &Path {
        &self.folder
    }

    /// A new folder in the place of the old one, with what every piece is linked from.
    pub fn begin<'a>(&self, object: &[u8], libraries: impl Iterator<Item = &'a str>) -> Result<(), Box<dyn Error>> {
        self.forget()?;
        let folder = self.folder.join(LIBRARIES);
        fs::create_dir_all(&folder)?;
        fs::write(self.folder.join(OBJECT), object)?;
        for (number, library) in libraries.enumerate() {
            fs::copy(library, folder.join(format!("{number:03}.rlib")))?;
        }
        Ok(())
    }

    pub fn keep(&self, name: &str, file: &[u8]) -> io::Result<()> {
        fs::write(self.folder.join(name), file)
    }

    pub fn keep_table(&self, table: &str) -> io::Result<()> {
        fs::write(self.folder.join(TABLE), table)
    }

    /// Nothing when there are none.
    pub fn table(&self) -> String {
        fs::read_to_string(self.folder.join(TABLE)).unwrap_or_default()
    }

    pub fn forget(&self) -> io::Result<()> {
        match fs::remove_dir_all(&self.folder) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
            _ => Ok(()),
        }
    }

    /// Puts all of it beside another copy of the program too.
    pub fn bring_to(&self, other: &Self) -> io::Result<()> {
        other.forget()?;
        for folder in ["", LIBRARIES] {
            fs::create_dir_all(other.folder.join(folder))?;
            for file in fs::read_dir(self.folder.join(folder))? {
                let (from, to) = (file?.path(), other.folder.join(folder));
                if let (true, Some(name)) = (from.is_file(), from.file_name()) {
                    fs::hard_link(&from, to.join(name)).or_else(|_| fs::copy(&from, to.join(name)).map(|_| ()))?;
                }
            }
        }
        Ok(())
    }

    /// The files for the card, by their names. An error when they do not belong to this program, which would take none.
    pub fn files(&self, program: &[u8]) -> Result<BTreeMap<String, Vec<u8>>, Box<dyn Error>> {
        let Some(build) = build_of(program)? else { return Ok(BTreeMap::new()) };
        let mut files = BTreeMap::new();
        for file in fs::read_dir(&self.folder).map_err(|why| self.is_not_of_it(&why))? {
            let path = file?.path();
            let name = path.file_name().and_then(|name| name.to_str()).filter(|name| name.ends_with(PIECE));
            if let Some(name) = name {
                files.insert(name.to_owned(), self.file(name, build)?);
            }
        }
        Ok(files)
    }

    fn file(&self, name: &str, build: Build) -> Result<Vec<u8>, Box<dyn Error>> {
        let path = self.folder.join(name);
        let file = fs::read(&path).map_err(|why| format!("{}: {why}", path.display()))?;
        let is_ours = file.first_chunk().and_then(origin).is_some_and(|(other, _)| other == build);
        if is_ours { Ok(file) } else { Err(self.is_not_of_it(&format!("{name} is of another build"))) }
    }

    fn is_not_of_it(&self, why: &dyn std::fmt::Display) -> Box<dyn Error> {
        format!(
            "the program has pieces, and {} is not what belongs to it ({why}): `cargo firmware` makes both",
            self.folder.display()
        )
        .into()
    }

    /// Links one of them as if it started there.
    pub fn link(
        &self,
        workspace: &Workspace,
        name: &str,
        at: u32,
        into: &Path,
        more: &[&str],
    ) -> Result<(), Box<dyn Error>> {
        let mut libraries: Vec<_> =
            fs::read_dir(self.folder.join(LIBRARIES))?.map(|file| Ok(file?.path())).collect::<io::Result<_>>()?;
        libraries.sort();
        let libraries =
            libraries.iter().map(|path| path.to_str().ok_or("a path is no text")).collect::<Result<Vec<_>, _>>()?;
        let more = [more, &libraries].concat();
        Linker::find(workspace, SCRIPT)?.link(name, &self.folder.join(OBJECT), &[(START, at)], into, &more)
    }

    /// The program of a piece, with what the compiler wrote for a debugger. It is as large as that of the firmware, so it is
    /// only made for who asks. An error when it is not the one that this firmware loads.
    pub fn described(&self, workspace: &Workspace, name: &str, firmware: &[u8]) -> Result<PathBuf, Box<dyn Error>> {
        let build = build_of(firmware)?.ok_or("this firmware has no pieces")?;
        let file = self.file(name, build)?;
        let into = workspace.parts_folder().join("described").join(name);
        self.link(workspace, name, 0, &into, &NOWHERE)?;
        let image = Program::read(&fs::read(&into)?, &[0])?.place(&[0], 0)?.image;
        if !file[HEADER..].starts_with(&image) {
            return Err(format!("{name} did not come from {}", self.folder.display()).into());
        }
        Ok(into)
    }
}

/// What is written about a function that the linker left out is at 0 otherwise, as the start of a piece is. In
/// `.debug_ranges` the highest number means something else, and 1 to 1 is nowhere.
pub const NOWHERE: [&str; 4] =
    ["-z", "dead-reloc-in-nonalloc=.debug_*=0xffffffff", "-z", "dead-reloc-in-nonalloc=.debug_ranges=1"];

/// The number that a program has in common with its pieces. None when it asks for none.
fn build_of(program: &[u8]) -> Result<Option<Build>, Box<dyn Error>> {
    let file = object::File::parse(program)?;
    let Some(symbol) = file.symbols().find(|symbol| symbol.name() == Ok(PIECES_BUILD)) else { return Ok(None) };
    let section = file.section_by_index(symbol.section_index().ok_or("the number of its pieces is nowhere")?)?;
    let bytes = section.data_range(symbol.address(), 16)?.ok_or("the number of its pieces is not in its file")?;
    Ok(Some(Build(bytes.try_into()?)))
}
