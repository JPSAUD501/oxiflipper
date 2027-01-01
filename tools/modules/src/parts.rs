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

use object::{Object, ObjectSymbol, read::elf::ElfFile32};
use oxiflipper_hash::sha256;
use oxiflipper_modules::{Build, HEADER, Version, header};

use crate::{
    Program, TARGET, Workspace, hex,
    linker::{Linker, names},
    run, write,
};

const PACKAGE: &str = "oxiflipper-firmware-modules";
/// Beside the files of the parts: what `firmware/build.rs` reads of them.
const MANIFEST: &str = "manifest";
/// How the name of each part ends, and that of nothing else in the library.
pub(crate) const END: &str = ".mod";
const SCRIPT: &str = include_str!("../../../firmware/modules/module.x");
/// Where a part starts, as the script calls it.
pub const START: &str = "_base";
/// Where each part is linked a second time. For most of its addresses, the lower half carries there. Where none does, a
/// carry that was forgotten or taken from another address would give the same, and nobody would see it.
pub const ELSEWHERE: u32 = 0x2001_E008;

const VERSION: &str = env!("CARGO_PKG_VERSION");

/// The version of the firmware, which all files of it say.
pub fn numbers() -> Result<Version, Box<dyn Error>> {
    let numbers: Vec<u16> = VERSION.split('.').map(str::parse).collect::<Result<_, _>>()?;
    Ok(Version::try_from(numbers).map_err(|_| format!("{VERSION} has no three numbers"))?)
}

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
    /// How much of it, from its start, is only there for when something is wrong.
    pub cold: u32,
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
pub struct Linked {
    pub name: String,
    pub path: PathBuf,
    pub program: Program,
    /// The same one somewhere else.
    pub other: Program,
}

impl Linked {
    /// The part and what comes after its header in the file. `lent` is all that the firmware lends to anybody.
    pub fn part(mut self, lent: &BTreeSet<String>) -> Result<(Part, Vec<u8>), String> {
        self.program.number(lent)?;
        self.other.number(lent)?;
        let placed = self.program.place(&[0], 0)?;
        if self.program != self.other || placed.moved(ELSEWHERE)? != self.program.place(&[0], ELSEWHERE)?.image {
            return Err("it is not what the linker makes of it when it is moved".into());
        }
        let cold = cold(&self.path).map_err(|why| why.to_string())?;
        let piece = &self.program.pieces[0];
        let part = Part {
            name: format!("{}{END}", self.name),
            image: placed.image.len(),
            cold,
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
        let numbers = numbers()?;
        let mut parts = Parts { version: VERSION, all: Vec::new() };
        let mut manifest = format!("build {}\n", hex(&build.0));
        for name in &lent {
            writeln!(manifest, "lent {name}")?;
        }
        for (mut part, body) in made {
            part.file = [&header(build, numbers)[..], &body].concat();
            part.hash = sha256(&[&part.file]);
            let Part { name, file, hash, image, cold, zeros, moves, work, .. } = &part;
            writeln!(manifest, "module {name} {} {image} {cold} {zeros} {moves} {work}", hex(hash))?;
            write(&folder.join(name), file)?;
            parts.all.push(part);
        }
        write(&folder.join(MANIFEST), manifest.as_bytes())?;
        Ok(parts)
    }

    /// The program of a part, with what the compiler wrote for a debugger. That makes one from the library so large that
    /// only whoever asks for it gets it.
    pub fn described(&self, part: &Part) -> Result<PathBuf, Box<dyn Error>> {
        if let Some(program) = part.program.as_ref().filter(|path| path.starts_with(self.engine_folder())) {
            return Ok(program.clone());
        }
        self.link_described(part.stem(), &self.library()?)
    }

    fn link_described(&self, name: &str, library: &Path) -> Result<PathBuf, Box<dyn Error>> {
        let into = self.parts_folder().join("described").join(name);
        // What is written about a function that the linker left out is at 0 otherwise, as the start of the part is. In
        // `.debug_ranges` the highest number means something else, and 1 to 1 is nowhere.
        let elsewhere = [".debug_*=0xffffffff", ".debug_ranges=1"]
            .map(|at| ["-z".to_owned(), format!("dead-reloc-in-nonalloc={at}")]);
        let elsewhere = elsewhere.as_flattened().iter().map(String::as_str).collect::<Vec<_>>();
        Linker::find(self, SCRIPT)?.link(name, library, &[(START, 0)], &into, &elsewhere)?;
        Ok(into)
    }

    /// What the parts of the last build came from.
    pub fn last_parts(&self) -> Origin {
        let engine = self.engine_folder().join("at-0").join(TARGET).join("release");
        Origin { files: self.parts_folder(), library: self.library_file(), engine }
    }

    fn library_file(&self) -> PathBuf {
        let target = self.parts_folder().join("build").join(TARGET).join("parts");
        target.join(format!("lib{}.a", PACKAGE.replace('-', "_")))
    }

    fn library(&self) -> Result<PathBuf, Box<dyn Error>> {
        let target = self.parts_folder().join("build");
        let mut cargo = Command::new(env::var_os("CARGO").unwrap_or("cargo".into()));
        cargo.current_dir(&self.root).args(["rustc", "--locked", "--profile", "parts", "--target", TARGET]);
        cargo.args(["--package", PACKAGE, "--features", "code", "--crate-type", "staticlib", "--target-dir"]);
        run(cargo.arg(&target))?;
        Ok(self.library_file())
    }
}

/// What it takes to say where in its source an address of a part is. Each part with what the compiler wrote for a debugger
/// is nearly as large as the library, so only the library is kept. The script engine is a program for each of its pieces.
pub struct Origin {
    /// Has the file of each part, as it is on the card.
    pub files: PathBuf,
    /// All but the script engine are linked from this.
    pub library: PathBuf,
    /// Has the programs of that.
    pub engine: PathBuf,
}

impl Origin {
    /// Where they are in a folder of [`Origin::keep`].
    pub fn kept(folder: &Path) -> Self {
        Self { files: folder.join("parts"), library: folder.join("parts.a"), engine: folder.join("engine") }
    }

    /// Copies them there.
    pub fn keep(&self, parts: &Parts, folder: &Path) -> Result<(), Box<dyn Error>> {
        let to = Self::kept(folder);
        fs::create_dir_all(&to.files)?;
        fs::copy(&self.library, &to.library)?;
        fs::copy(self.files.join(MANIFEST), to.files.join(MANIFEST))?;
        fs::create_dir_all(&to.engine)?;
        for part in &parts.all {
            fs::write(to.files.join(&part.name), &part.file)?;
            let program = self.engine.join(part.stem());
            if program.is_file() {
                fs::copy(program, to.engine.join(part.stem()))?;
            }
        }
        Ok(())
    }

    /// The program of a part, as [`Workspace::described`] makes it. An error when it is not the one that this firmware
    /// loads.
    pub fn described(&self, workspace: &Workspace, name: &str, firmware: &[u8]) -> Result<PathBuf, Box<dyn Error>> {
        let path = self.files.join(name).with_extension(&END[1..]);
        let file = fs::read(&path).map_err(|why| format!("{}: {why}", path.display()))?;
        // The firmware has the hash of each part that it loads.
        let hash = sha256(&[&file]);
        if !firmware.windows(hash.len()).any(|bytes| bytes == hash) {
            return Err(format!("{} is not of the same build as this firmware", path.display()).into());
        }
        let of_engine = Some(self.engine.join(name)).filter(|program| program.is_file());
        let into = of_engine.map_or_else(|| workspace.link_described(name, &self.library), Ok)?;
        let mut program = Program::read(&fs::read(&into)?, &[0])?;
        program.number(&self.lent()?)?;
        let image = program.place(&[0], 0)?.image;
        if !file[HEADER..].starts_with(&image) {
            return Err(format!("{} did not come from {}", path.display(), into.display()).into());
        }
        Ok(into)
    }

    /// The names of what the firmware lends, in the order of their numbers.
    fn lent(&self) -> Result<BTreeSet<String>, Box<dyn Error>> {
        let manifest = fs::read_to_string(self.files.join(MANIFEST))?;
        Ok(manifest.lines().filter_map(|line| line.strip_prefix("lent ")).map(str::to_owned).collect())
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

/// Where the script says that the functions end which are only called when something is wrong. The program starts at 0.
fn cold(program: &Path) -> Result<u32, Box<dyn Error>> {
    let bytes = fs::read(program)?;
    let file = ElfFile32::<object::Endianness>::parse(&*bytes)?;
    let end = file.symbols().find(|symbol| symbol.name() == Ok("_cold_end"));
    Ok(end.ok_or("the script does not say where the cold functions end")?.address().try_into()?)
}
