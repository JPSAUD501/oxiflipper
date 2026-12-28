// SPDX-License-Identifier: GPL-3.0-only

//! The parts of the firmware that are on the card. All of them are compiled at once, into one static library, and each is
//! linked from that by its own name. So a part has nothing of another one, the slow half of the work is done once however
//! many there are, and their list is only in `firmware/modules/src/lib.rs`.
//!
//! The [script engine](crate::engine) comes with them, in pieces of its own.
//!
//! What the compiler calls by itself is in none of them, because the firmware lends it. The `manifest` has the names of
//! these functions by their numbers, and `firmware/build.rs` makes the list of their addresses from that.

use std::{
    collections::BTreeSet,
    env,
    error::Error,
    fmt::Write as _,
    fs,
    path::{Path, PathBuf},
    process::Command,
    thread,
};

use oxiflipper_hash::sha256;
use oxiflipper_modules::{Build, Version, header};

use crate::{
    Program, TARGET, Workspace, hex,
    linker::{Linker, names},
    run, write,
};

const PACKAGE: &str = "oxiflipper-firmware-modules";
/// How the name of each part ends, and that of nothing else in the library.
pub(crate) const END: &str = ".mod";
const SCRIPT: &str = include_str!("../../../firmware/modules/module.x");
/// Where a part starts, as the script calls it.
pub(crate) const START: &str = "_base";
/// Where each part is linked a second time. For most of its addresses, the lower half carries there. Where none does, a
/// carry that was forgotten or taken from another address would give the same, and nobody would see it.
pub(crate) const ELSEWHERE: u32 = 0x2001_E008;

/// The parts of one build.
pub struct Parts {
    pub version: &'static str,
    /// By their names.
    pub all: Vec<Part>,
}

#[derive(Default)]
pub struct Part {
    /// Of its file.
    pub name: String,
    pub file: Vec<u8>,
    /// Of the file.
    pub hash: [u8; 32],
    pub image: usize,
    pub zeros: u32,
    pub moves: usize,
    /// How many bytes a work takes while it goes on.
    pub work: u32,
    /// What the image is: code, constants, and data that starts with a value.
    pub sizes: [u64; 3],
    /// What it was made of. A library for scripts has no program.
    pub program: Option<PathBuf>,
}

impl Part {
    /// Its name without what every file of a part ends with.
    pub fn stem(&self) -> &str {
        self.name.trim_end_matches(END)
    }
}

/// The program of a part, from the linker.
pub(crate) struct Linked {
    pub name: String,
    pub path: PathBuf,
    pub program: Program,
    /// The same one somewhere else.
    pub other: Program,
}

impl Linked {
    /// The part and what comes after its header in the file. `lent` is all that the firmware lends to anybody.
    fn part(mut self, lent: &BTreeSet<String>) -> Result<(Part, Vec<u8>), String> {
        self.program.number(lent)?;
        self.other.number(lent)?;
        let placed = self.program.place(&[0], 0)?;
        if self.program != self.other || placed.moved(ELSEWHERE)? != self.program.place(&[0], ELSEWHERE)?.image {
            return Err("it is not what the linker makes of it when it is moved".into());
        }
        let piece = &self.program.pieces[0];
        let part = Part {
            name: format!("{}{END}", self.name),
            image: placed.image.len(),
            zeros: piece.zeros,
            moves: placed.moves.len(),
            sizes: piece.sizes,
            program: Some(self.path),
            ..Part::default()
        };
        Ok((part, [placed.image, placed.moves].concat()))
    }
}

impl Parts {
    /// What a computer can read of them: a line for each, with its name, the version of the firmware, how many bytes it has
    /// and their SHA-256. The firmware itself was built with all of this.
    pub fn list(&self) -> String {
        let lines = self.all.iter().map(|part| {
            let Part { name, file, hash, .. } = part;
            format!("{name} {} {} {}\n", self.version, file.len(), hex(hash))
        });
        lines.collect()
    }
}

impl Workspace {
    /// Where [`Workspace::parts`] puts the files, with the `manifest` that `firmware/build.rs` reads.
    pub fn parts_folder(&self) -> PathBuf {
        self.root.join("target/modules")
    }

    pub(crate) fn engine_folder(&self) -> PathBuf {
        self.parts_folder().join("script")
    }

    /// Makes all parts. What is the same as the last time is not written again, so whoever needs it is not built again.
    pub fn parts(&self) -> Result<Parts, Box<dyn Error>> {
        let folder = self.parts_folder();
        let library = self.library()?;
        let names = names(&fs::read(&library)?, END)?;
        let linker = Linker::find(self, SCRIPT)?;
        let linked = thread::scope(|scope| {
            let link = |name| linker.part(name, &library, &folder).map_err(|why| format!("{name}: {why}"));
            let threads: Vec<_> = names.iter().map(|name| scope.spawn(move || link(name))).collect();
            let ends =
                threads.into_iter().map(|thread| thread.join().map_err(|_| "a part was not linked to its end")?);
            ends.collect::<Result<Vec<_>, String>>()
        })?;

        let (engine, scripts) = self.engine()?;
        // What nobody calls is not kept in flash for this.
        let lent: BTreeSet<String> =
            linked.iter().chain(&engine).flat_map(|linked| linked.program.lent()).map(str::to_owned).collect();
        let pack = |linked: Linked| {
            let name = linked.name.clone();
            linked.part(&lent).map_err(|why| format!("{name}: {why}"))
        };
        let mut made = linked.into_iter().map(pack).collect::<Result<Vec<_>, _>>()?;
        for (part, body) in &mut made {
            part.work = u32::from_le_bytes(*body.first_chunk().ok_or("there is nothing in a part")?);
        }
        made.extend(engine.into_iter().map(pack).collect::<Result<Vec<_>, _>>()?);
        made.extend(scripts);

        let bodies: Vec<_> = made.iter().map(|(_, body)| sha256(&[body])).collect();
        let build = Build::of(&bodies, lent.iter().map(String::as_str));
        let version = env!("CARGO_PKG_VERSION");
        let numbers: Vec<u16> = version.split('.').map(str::parse).collect::<Result<_, _>>()?;
        let numbers = Version::try_from(numbers).map_err(|_| format!("{version} has no three numbers"))?;
        let mut parts = Parts { version, all: Vec::new() };
        let mut manifest = format!("build {}\n", hex(&build.0));
        for name in &lent {
            writeln!(manifest, "lent {name}")?;
        }
        for (mut part, body) in made {
            part.file = [&header(build, numbers)[..], &body].concat();
            part.hash = sha256(&[&part.file]);
            let Part { name, file, hash, image, zeros, moves, work, .. } = &part;
            writeln!(manifest, "module {name} {} {image} {zeros} {moves} {work}", hex(hash))?;
            write(&folder.join(name), file)?;
            parts.all.push(part);
        }
        write(&folder.join("manifest"), manifest.as_bytes())?;
        Ok(parts)
    }

    /// The program of a part, with what the compiler wrote for a debugger. That makes one from the library so large that
    /// only whoever asks for it gets it.
    pub fn described(&self, part: &Part) -> Result<PathBuf, Box<dyn Error>> {
        if let Some(program) = part.program.as_ref().filter(|path| path.starts_with(self.engine_folder())) {
            return Ok(program.clone());
        }
        let name = part.stem();
        let into = self.parts_folder().join("described").join(name);
        Linker::find(self, SCRIPT)?.link(name, &self.library()?, &[(START, 0)], &into, &[])?;
        Ok(into)
    }

    fn library(&self) -> Result<PathBuf, Box<dyn Error>> {
        let target = self.parts_folder().join("build");
        let mut cargo = Command::new(env::var_os("CARGO").unwrap_or("cargo".into()));
        cargo.current_dir(&self.root).args(["rustc", "--locked", "--profile", "parts", "--target", TARGET]);
        cargo.args(["--package", PACKAGE, "--features", "code", "--crate-type", "staticlib", "--target-dir"]);
        run(cargo.arg(&target))?;
        Ok(target.join(TARGET).join("parts").join(format!("lib{}.a", PACKAGE.replace('-', "_"))))
    }
}

impl Linker {
    /// The program of one part.
    fn part(&self, name: &str, library: &Path, folder: &Path) -> Result<Linked, String> {
        let read = |base: u32| -> Result<Program, Box<dyn Error>> {
            let into = folder.join(format!("at-{base:x}")).join(name);
            self.link(name, library, &[(START, base)], &into, &["--strip-debug"])?;
            Ok(Program::read(&fs::read(into)?, &[base])?)
        };
        let both = read(0).and_then(|program| Ok((program, read(ELSEWHERE)?)));
        let (program, other) = both.map_err(|why| why.to_string())?;
        Ok(Linked { name: name.to_owned(), path: folder.join("at-0").join(name), program, other })
    }
}
