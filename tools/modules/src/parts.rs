// SPDX-License-Identifier: GPL-3.0-only

//! The parts of the firmware that are on the card. Those of one area are compiled at once, into a static library, and each
//! is linked from that by its own name. So a part has nothing of another one, the slow half of the work is done once for
//! each area, and only for those that changed, and their list is only in `firmware/modules/src/lib.rs`. The commands of the
//! cable are one more such library, with the list in `commands.rs` beside it.
//!
//! The [script engine](crate::engine) comes with them, in pieces of its own.
//!
//! What the compiler calls by itself is in none of them, because the firmware lends it. The `manifest` has the names of
//! these functions by their numbers, and `firmware/build.rs` makes the list of their addresses from that.

use std::{
    collections::{BTreeMap, BTreeSet},
    error::Error,
    fmt::Write as _,
    fs, io,
    path::{Path, PathBuf},
    thread,
};

use object::{Object, ObjectSymbol, read::elf::ElfFile32};
use oxiflipper_hash::sha256;
use oxiflipper_modules::{Build, HEADER, Lengths, Listed, Version, header};

use crate::{
    Program, TARGET, Workspace, engine, hex,
    linker::{Linker, names},
    pieces::NOWHERE,
    run, write,
};

/// Has a folder for each area with parts, by its name, with the package that makes its library.
const AREAS: &str = "firmware/parts";
/// The parts of the areas, and those with commands.
const LISTS: [&str; 2] = ["firmware/modules/src/lib.rs", "firmware/modules/src/commands.rs"];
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
    /// What that was linked from, for what is no piece of the firmware.
    pub(crate) library: Option<Library>,
}

impl Part {
    /// Its name without what every file of a part ends with.
    pub fn stem(&self) -> &str {
        self.name.trim_end_matches(END)
    }

    /// For the list that the firmware has.
    pub fn lengths(&self) -> Result<Lengths, String> {
        let lengths = Lengths::new(self.image, self.cold, self.zeros, self.moves);
        lengths.ok_or_else(|| format!("the list of the firmware has no room for how long {} is", self.name))
    }

    /// How many bytes its file has, also before there is one.
    pub fn length(&self) -> usize {
        HEADER + self.image + self.moves
    }
}

/// What a part is linked from, and how.
#[derive(Clone)]
pub struct Library {
    file: PathBuf,
    script: &'static str,
    more: &'static [&'static str],
}

impl Library {
    fn of_area(file: PathBuf) -> Self {
        Self { file, script: SCRIPT, more: &[] }
    }

    /// With functions of the same bytes there once, a script that reads and writes files gets it wrong in the emulator
    /// (`script_test`). Why is not known.
    pub(crate) fn of_engine(file: PathBuf) -> Self {
        Self { file, script: engine::SCRIPT, more: &["--icf=none"] }
    }
}

/// The program of a part, from the linker.
pub struct Linked {
    pub name: String,
    pub path: PathBuf,
    /// A piece of the firmware has none.
    pub library: Option<Library>,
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
            library: self.library,
            ..Part::default()
        };
        Ok((part, [placed.image, placed.moves].concat()))
    }

    fn all_parts(all: Vec<Self>, lent: &BTreeSet<String>) -> Result<Vec<(Part, Vec<u8>)>, String> {
        let part = |linked: Self| {
            let name = linked.name.clone();
            linked.part(lent).map_err(|why| format!("{name}: {why}"))
        };
        all.into_iter().map(part).collect()
    }

    /// These are of areas, so each begins with what a work of it takes.
    fn parts_of_areas(all: Vec<Self>, lent: &BTreeSet<String>) -> Result<Vec<(Part, Vec<u8>)>, String> {
        let mut parts = Self::all_parts(all, lent)?;
        for (part, body) in &mut parts {
            part.work = u32::from_le_bytes(*body.first_chunk().ok_or("there is nothing in a part")?);
        }
        Ok(parts)
    }
}

/// What the firmware has to lend for these.
fn lent<'a>(linked: impl IntoIterator<Item = &'a Linked>) -> BTreeSet<String> {
    linked.into_iter().flat_map(|linked| linked.program.lent()).map(str::to_owned).collect()
}

/// What a computer can read of the files that the firmware loads: a line for each, with its name, the version of the
/// firmware, how many bytes it has and their SHA-256. The firmware itself was built with all of this.
pub fn list(files: &BTreeMap<String, Vec<u8>>) -> String {
    let lines = files.iter().map(|(name, file)| format!("{name} {VERSION} {} {}\n", file.len(), hex(&sha256(&[file]))));
    lines.collect()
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
        let linked = self.linked(&self.areas()?)?;
        for list in LISTS {
            let parts = fs::read_to_string(self.root.join(list))?;
            for file in parts.split('"').filter(|word| word.ends_with(END)) {
                if !linked.iter().any(|part| file.strip_suffix(END) == Some(&part.name)) {
                    return Err(format!("{file} is in {list}, and no package in {AREAS} makes it").into());
                }
            }
        }

        let (engine, scripts) = self.engine()?;
        // What nobody calls is not kept in flash for this.
        let lent = lent(linked.iter().chain(&engine));
        let mut made = Linked::parts_of_areas(linked, &lent)?;
        made.extend(Linked::all_parts(engine, &lent)?);
        made.extend(scripts);

        let bodies: Vec<_> = made.iter().map(|(_, body)| sha256(&[body])).collect();
        let build = Build::of(&bodies, lent.iter().map(String::as_str));
        let numbers = numbers()?;
        let mut parts = Parts { all: Vec::new() };
        let mut manifest = format!("build {}\n", hex(&build.0));
        for name in &lent {
            writeln!(manifest, "lent {name}")?;
        }
        for (mut part, body) in made {
            part.file = [&header(build, numbers)[..], &body].concat();
            part.hash = sha256(&[&part.file]);
            part.lengths()?;
            let Part { name, file, hash, image, cold, zeros, moves, work, .. } = &part;
            writeln!(manifest, "module {name} {} {image} {cold} {zeros} {moves} {work}", hex(hash))?;
            write(&folder.join(name), file)?;
            parts.all.push(part);
        }
        write(&folder.join(MANIFEST), manifest.as_bytes())?;
        Ok(parts)
    }

    /// Only the parts of these areas, to see what each takes. No firmware can be made with them, because it knows the
    /// number of a build, which comes from all parts. So this writes no file for the card and no `manifest`.
    pub fn parts_of(&self, areas: &[String]) -> Result<Vec<Part>, Box<dyn Error>> {
        let all = self.areas()?;
        if let Some(other) = areas.iter().find(|area| !all.contains(area)) {
            return Err(format!("no area {other} has parts, only {}", all.join(", ")).into());
        }
        let linked = self.linked(areas)?;
        let lent = lent(&linked);
        Ok(Linked::parts_of_areas(linked, &lent)?.into_iter().map(|(part, _)| part).collect())
    }

    /// The program of a part, with what the compiler wrote for a debugger. That makes one from the library so large that
    /// only whoever asks for it gets it.
    pub fn described(&self, part: &Part) -> Result<PathBuf, Box<dyn Error>> {
        match &part.library {
            Some(library) => self.link_described(part.stem(), library),
            None => Ok(part.program.clone().ok_or("it has no program")?),
        }
    }

    fn link_described(&self, name: &str, library: &Library) -> Result<PathBuf, Box<dyn Error>> {
        let into = self.parts_folder().join("described").join(name);
        let more = [library.more, &NOWHERE].concat();
        Linker::find(self, library.script)?.link(name, &library.file, &[(START, 0)], &into, &more)?;
        Ok(into)
    }

    /// What the parts of the last build came from.
    pub fn last_parts(&self) -> Result<Origin, Box<dyn Error>> {
        let engine = self.engine_libraries();
        Ok(Origin { files: self.parts_folder(), libraries: self.library_files(&self.areas()?), engine })
    }

    /// The names of all areas that have parts.
    fn areas(&self) -> Result<Vec<String>, Box<dyn Error>> {
        let mut areas = Vec::new();
        for folder in fs::read_dir(self.root.join(AREAS))? {
            areas.push(folder?.file_name().into_string().map_err(|_| "the name of an area is not a text")?);
        }
        areas.sort();
        Ok(areas)
    }

    /// Compiles these areas and links all their parts, by their names.
    fn linked(&self, areas: &[String]) -> Result<Vec<Linked>, Box<dyn Error>> {
        let mut parts = Vec::new();
        for library in self.libraries(areas)? {
            let names = names(&fs::read(&library)?, END)?;
            if names.is_empty() {
                return Err(format!("{} has none of the parts in {}", library.display(), LISTS.join(" and ")).into());
            }
            parts.extend(names.into_iter().map(|name| (name, Library::of_area(library.clone()))));
        }
        parts.sort_by(|(one, _), (other, _)| one.cmp(other));
        if let Some([(name, _), _]) = parts.array_windows().find(|[one, next]| one.0 == next.0) {
            return Err(format!("two areas have a {name}{END}").into());
        }
        self.link_all(&parts)
    }

    /// Links each of these by its name, all at a time.
    pub(crate) fn link_all(&self, parts: &[(String, Library)]) -> Result<Vec<Linked>, Box<dyn Error>> {
        let (folder, program) = (self.parts_folder(), Linker::program(self)?);
        let link = |name: &str, library: &Library| {
            let linker = Linker::new(program.clone(), library.script);
            linker.part(name, library, &folder).map_err(|why| format!("{name}: {why}"))
        };
        Ok(thread::scope(|scope| {
            let threads: Vec<_> = parts.iter().map(|(name, library)| scope.spawn(|| link(name, library))).collect();
            let ends =
                threads.into_iter().map(|thread| thread.join().map_err(|_| "a part was not linked to its end")?);
            ends.collect::<Result<_, String>>()
        })?)
    }

    fn library_files(&self, areas: &[String]) -> Vec<PathBuf> {
        let made = self.parts_folder().join("build").join(TARGET).join("parts");
        areas.iter().map(|area| made.join(format!("lib{}.a", package(area).replace('-', "_")))).collect()
    }

    /// One cargo compiles all of them, so what they share is compiled once. As many are made at the same time as it may do
    /// things at once (`CARGO_BUILD_JOBS`), and each needs up to 1 GB of memory.
    fn libraries(&self, areas: &[String]) -> Result<Vec<PathBuf>, Box<dyn Error>> {
        let target = self.parts_folder().join("build");
        let mut cargo = self.for_chip("build");
        cargo.args(["--profile", "parts", "--target-dir"]).arg(&target);
        run(cargo.args(areas.iter().flat_map(|area| ["--package".to_owned(), package(area)])))?;
        Ok(self.library_files(areas))
    }
}

/// The package that makes the library of an area.
fn package(area: &str) -> String {
    format!("oxiflipper-firmware-{area}")
}

/// What it takes to say where in its source an address of a part is. Each part with what the compiler wrote for a debugger
/// is nearly as large as the library of its area, so only the libraries are kept.
pub struct Origin {
    /// Has the file of each part, as it is on the card.
    pub files: PathBuf,
    /// One for each area.
    pub libraries: Vec<PathBuf>,
    /// Has one for each part of the script engine.
    pub engine: PathBuf,
}

impl Origin {
    /// What is in a folder of [`Origin::keep`].
    pub fn kept(folder: &Path) -> Result<Self, Box<dyn Error>> {
        let [files, libraries, engine] = Self::folders(folder);
        let libraries = fs::read_dir(libraries)?.map(|file| Ok(file?.path())).collect::<io::Result<_>>()?;
        Ok(Self { files, libraries, engine })
    }

    fn folders(folder: &Path) -> [PathBuf; 3] {
        ["parts", "libraries", "engine"].map(|name| folder.join(name))
    }

    /// Copies them there.
    pub fn keep(&self, parts: &Parts, folder: &Path) -> Result<(), Box<dyn Error>> {
        let folders = Self::folders(folder);
        for folder in &folders {
            fs::create_dir_all(folder)?;
        }
        let [files, libraries, engine] = folders;
        for library in &self.libraries {
            fs::copy(library, libraries.join(library.file_name().ok_or("a library has no name")?))?;
        }
        fs::copy(self.files.join(MANIFEST), files.join(MANIFEST))?;
        for part in &parts.all {
            fs::write(files.join(&part.name), &part.file)?;
            let library = engine::library(part.stem());
            if self.engine.join(&library).is_file() {
                fs::copy(self.engine.join(&library), engine.join(&library))?;
            }
        }
        Ok(())
    }

    /// The program of a part, as [`Workspace::described`] makes it. An error when it is not the one that this firmware
    /// loads.
    pub fn described(&self, workspace: &Workspace, name: &str, firmware: &[u8]) -> Result<PathBuf, Box<dyn Error>> {
        let path = self.files.join(name).with_extension(&END[1..]);
        let file = fs::read(&path).map_err(|why| format!("{}: {why}", path.display()))?;
        // The firmware has the sum of each part that it loads.
        let sum = Listed::sum(&sha256(&[&file]));
        if !firmware.windows(sum.len()).any(|bytes| bytes == sum) {
            return Err(format!("{} is not of the same build as this firmware", path.display()).into());
        }
        let of_engine = self.engine.join(engine::library(name));
        let library = if of_engine.is_file() {
            Library::of_engine(of_engine)
        } else {
            Library::of_area(self.library_of(name)?.to_owned())
        };
        let into = workspace.link_described(name, &library)?;
        let mut program = Program::read(&fs::read(&into)?, &[0])?;
        program.number(&self.lent()?)?;
        let image = program.place(&[0], 0)?.image;
        if !file[HEADER..].starts_with(&image) {
            return Err(format!("{} did not come from {}", path.display(), into.display()).into());
        }
        Ok(into)
    }

    fn library_of(&self, name: &str) -> Result<&Path, Box<dyn Error>> {
        for library in &self.libraries {
            if names(&fs::read(library)?, END)?.iter().any(|part| part == name) {
                return Ok(library);
            }
        }
        Err(format!("no library here has {name}{END}").into())
    }

    /// The names of what the firmware lends, in the order of their numbers.
    fn lent(&self) -> Result<BTreeSet<String>, Box<dyn Error>> {
        let manifest = fs::read_to_string(self.files.join(MANIFEST))?;
        Ok(manifest.lines().filter_map(|line| line.strip_prefix("lent ")).map(str::to_owned).collect())
    }
}

impl Linker {
    /// The program of one part.
    fn part(&self, name: &str, library: &Library, folder: &Path) -> Result<Linked, String> {
        let read = |base: u32| -> Result<Program, Box<dyn Error>> {
            let into = folder.join(format!("at-{base:x}")).join(name);
            let more = [library.more, &["--strip-debug"]].concat();
            self.link(name, &library.file, &[(START, base)], &into, &more)?;
            Ok(Program::read(&fs::read(into)?, &[base])?)
        };
        let both = read(0).and_then(|program| Ok((program, read(ELSEWHERE)?)));
        let (program, other) = both.map_err(|why| why.to_string())?;
        let (path, library) = (folder.join("at-0").join(name), Some(library.clone()));
        Ok(Linked { name: name.to_owned(), path, library, program, other })
    }
}

/// Where the script says that the functions end which are only called when something is wrong. The program starts at 0.
fn cold(program: &Path) -> Result<u32, Box<dyn Error>> {
    let bytes = fs::read(program)?;
    let file = ElfFile32::<object::Endianness>::parse(&*bytes)?;
    let end = file.symbols().find(|symbol| symbol.name() == Ok("_cold_end"));
    Ok(end.ok_or("the script does not say where the cold functions end")?.address().try_into()?)
}
