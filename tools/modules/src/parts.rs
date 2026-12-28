// SPDX-License-Identifier: GPL-3.0-only

//! The parts of the firmware that are on the card. All of them are compiled at once, into one static library, and each is
//! linked from that by its own name. So a part has nothing of another one, the slow half of the work is done once however
//! many there are, and their list is only in `firmware/modules/src/lib.rs`.

use std::{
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
/// How the name of each part ends, and that of nothing else in the library.
const END: &str = ".mod";
const SCRIPT: &str = "firmware/modules/module.x";
/// Where a part starts, as the script calls it.
const START: &str = "_base";
/// Where each part is linked a second time. For most of its addresses, the lower half carries there. Where none does, a
/// carry that was forgotten or taken from another address would give the same, and nobody would see it.
const ELSEWHERE: u32 = 0x2001_E008;

/// The parts of one build.
pub struct Parts {
    pub version: &'static str,
    /// By their names.
    pub all: Vec<Part>,
}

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
}

impl Part {
    /// Its name without what every file of a part ends with.
    pub fn stem(&self) -> &str {
        self.name.trim_end_matches(END)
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

    /// Makes all parts. What is the same as the last time is not written again, so whoever needs it is not built again.
    pub fn parts(&self) -> Result<Parts, Box<dyn Error>> {
        let folder = self.parts_folder();
        let library = self.library()?;
        let names = names(&fs::read(&library)?, END)?;
        let linker = Linker::find(self, SCRIPT)?;
        let made = thread::scope(|scope| {
            let link = |name| linker.part(name, &library, &folder).map_err(|why| format!("{name}: {why}"));
            let threads: Vec<_> = names.iter().map(|name| scope.spawn(move || link(name))).collect();
            let ends =
                threads.into_iter().map(|thread| thread.join().map_err(|_| "a part was not linked to its end")?);
            ends.collect::<Result<Vec<_>, String>>()
        })?;

        let bodies: Vec<_> = made.iter().map(|(_, body)| sha256(&[body])).collect();
        let build = Build::of(&bodies);
        let version = env!("CARGO_PKG_VERSION");
        let numbers: Vec<u16> = version.split('.').map(str::parse).collect::<Result<_, _>>()?;
        let numbers = Version::try_from(numbers).map_err(|_| format!("{version} has no three numbers"))?;
        let mut parts = Parts { version, all: Vec::new() };
        let mut manifest = format!("build {}\n", hex(&build.0));
        for (mut part, body) in made {
            part.file = [&header(build, numbers)[..], &body].concat();
            part.hash = sha256(&[&part.file]);
            let Part { name, file, hash, image, cold, zeros, moves, work, .. } = &part;
            writeln!(manifest, "module {name} {} {image} {cold} {zeros} {moves} {work}", hex(hash))?;
            write(&folder.join(name), file)?;
            parts.all.push(part);
        }
        write(&folder.join("manifest"), manifest.as_bytes())?;
        Ok(parts)
    }

    /// The program that a part was made of.
    pub fn program_of(&self, part: &Part) -> PathBuf {
        self.parts_folder().join("at-0").join(part.stem())
    }

    /// The same with what the compiler wrote for a debugger. That makes it so large that only
    /// whoever asks for it gets it.
    pub fn described(&self, name: &str) -> Result<PathBuf, Box<dyn Error>> {
        self.link_described(name, &self.library()?)
    }

    fn link_described(&self, name: &str, library: &Path) -> Result<PathBuf, Box<dyn Error>> {
        let name = name.trim_end_matches(END);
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
        Origin { files: self.parts_folder(), library: self.library_file() }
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
/// is nearly as large as the library, so only the library is kept.
pub struct Origin {
    /// Has the file of each part, as it is on the card.
    pub files: PathBuf,
    /// All of them are linked from this.
    pub library: PathBuf,
}

impl Origin {
    /// Where they are in a folder of [`Origin::keep`].
    pub fn kept(folder: &Path) -> Self {
        Self { files: folder.join("parts"), library: folder.join("parts.a") }
    }

    /// Copies them there.
    pub fn keep(&self, parts: &Parts, folder: &Path) -> Result<(), Box<dyn Error>> {
        let to = Self::kept(folder);
        fs::create_dir_all(&to.files)?;
        fs::copy(&self.library, &to.library)?;
        parts.all.iter().try_for_each(|part| fs::write(to.files.join(&part.name), &part.file))?;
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
        let into = workspace.link_described(name, &self.library)?;
        let image = Program::read(&fs::read(&into)?, &[0])?.place(&[0], 0)?.image;
        if !file[HEADER..].starts_with(&image) {
            return Err(format!("{} did not come from {}", path.display(), self.library.display()).into());
        }
        Ok(into)
    }
}

impl Linker {
    /// One part, still without its header, and what comes after that.
    fn part(&self, name: &str, library: &Path, folder: &Path) -> Result<(Part, Vec<u8>), String> {
        let read = |base: u32| -> Result<Program, Box<dyn Error>> {
            let into = folder.join(format!("at-{base:x}")).join(name);
            self.link(name, library, &[(START, base)], &into, &["--strip-debug"])?;
            Ok(Program::read(&fs::read(into)?, &[base])?)
        };
        let both = read(0).and_then(|program| Ok((program, read(ELSEWHERE)?)));
        let (program, other) = both.map_err(|why| why.to_string())?;
        let placed = program.place(&[0], 0)?;
        if program != other || placed.moved(ELSEWHERE)? != program.place(&[0], ELSEWHERE)?.image {
            return Err("it is not what the linker makes of it when it is moved".into());
        }
        let cold = cold(&folder.join("at-0").join(name)).map_err(|why| why.to_string())?;
        let work = placed.image.first_chunk().ok_or("there is nothing in it")?;
        let body = [&placed.image[..], &placed.moves].concat();
        let part = Part {
            name: format!("{name}{END}"),
            file: Vec::new(),
            hash: [0; 32],
            image: placed.image.len(),
            cold,
            zeros: program.pieces[0].zeros,
            moves: placed.moves.len(),
            work: u32::from_le_bytes(*work),
            sizes: program.pieces[0].sizes,
        };
        Ok((part, body))
    }
}

/// Where the script says that the functions end which are only called when something is wrong. The program starts at 0.
fn cold(program: &Path) -> Result<u32, Box<dyn Error>> {
    let bytes = fs::read(program)?;
    let file = ElfFile32::<object::Endianness>::parse(&*bytes)?;
    let end = file.symbols().find(|symbol| symbol.name() == Ok("_cold_end"));
    Ok(end.ok_or("the script does not say where the cold functions end")?.address().try_into()?)
}
