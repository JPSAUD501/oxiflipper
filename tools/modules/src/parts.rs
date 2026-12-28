// SPDX-License-Identifier: GPL-3.0-only

//! The parts of the firmware that are on the card. Those of one area are compiled at once, into a static library, and each
//! is linked from that by its own name. So a part has nothing of another one, the slow half of the work is done once for
//! each area, and only for those that changed, and their list is only in `firmware/modules/src/lib.rs`.
//!
//! The [script engine](crate::engine) comes with them, in pieces of its own.
//!
//! What the compiler calls by itself is in none of them, because the firmware lends it. The `manifest` has the names of
//! these functions by their numbers, and `firmware/build.rs` makes the list of their addresses from that.

use std::{
    collections::BTreeSet,
    error::Error,
    fmt::Write as _,
    fs,
    path::{Path, PathBuf},
    thread,
};

use oxiflipper_hash::sha256;
use oxiflipper_modules::{Build, HEADER, Version, header};

use crate::{
    Program, TARGET, Workspace, hex,
    linker::{Linker, names},
    run, write,
};

/// Has a folder for each area with parts, by its name, with the package that makes its library.
const AREAS: &str = "firmware/parts";
const LIST: &str = "firmware/modules/src/lib.rs";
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
    /// What that was linked from, for the part of an area.
    pub(crate) library: Option<PathBuf>,
}

impl Part {
    /// Its name without what every file of a part ends with.
    pub fn stem(&self) -> &str {
        self.name.trim_end_matches(END)
    }

    /// How many bytes its file has, also before there is one.
    pub fn length(&self) -> usize {
        HEADER + self.image + self.moves
    }
}

/// The program of a part, from the linker.
pub(crate) struct Linked {
    pub name: String,
    pub path: PathBuf,
    /// Only the part of an area has one.
    pub library: Option<PathBuf>,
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
        let linked = self.linked(&self.areas()?)?;
        let list = fs::read_to_string(self.root.join(LIST))?;
        for file in list.split('"').filter(|word| word.ends_with(END)) {
            if !linked.iter().any(|part| file.strip_suffix(END) == Some(&part.name)) {
                return Err(format!("{file} is in {LIST}, and no package in {AREAS} makes it").into());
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
        let Some(library) = &part.library else {
            return Ok(part.program.clone().ok_or("it has no program")?);
        };
        let name = part.stem();
        let into = self.parts_folder().join("described").join(name);
        Linker::find(self, SCRIPT)?.link(name, library, &[(START, 0)], &into, &[])?;
        Ok(into)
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
        let folder = self.parts_folder();
        let mut parts = Vec::new();
        for library in self.libraries(areas)? {
            let names = names(&fs::read(&library)?, END)?;
            if names.is_empty() {
                return Err(format!("{} has none of the parts in {LIST}", library.display()).into());
            }
            parts.extend(names.into_iter().map(|name| (name, library.clone())));
        }
        parts.sort();
        if let Some([(name, _), _]) = parts.array_windows().find(|[one, next]| one.0 == next.0) {
            return Err(format!("two areas have a {name}{END}").into());
        }
        let linker = Linker::find(self, SCRIPT)?;
        Ok(thread::scope(|scope| {
            let link =
                |name: &str, library| linker.part(name, library, &folder).map_err(|why| format!("{name}: {why}"));
            let threads: Vec<_> =
                parts.iter().map(|(name, library)| scope.spawn(move || link(name, library))).collect();
            let ends =
                threads.into_iter().map(|thread| thread.join().map_err(|_| "a part was not linked to its end")?);
            ends.collect::<Result<_, String>>()
        })?)
    }

    /// One cargo compiles all of them, so what they share is compiled once. As many are made at the same time as it may do
    /// things at once (`CARGO_BUILD_JOBS`), and each needs up to 1 GB of memory.
    fn libraries(&self, areas: &[String]) -> Result<Vec<PathBuf>, Box<dyn Error>> {
        let target = self.parts_folder().join("build");
        let packages: Vec<_> = areas.iter().map(|area| format!("oxiflipper-firmware-{area}")).collect();
        let mut cargo = self.cargo();
        cargo.args(["build", "--locked", "--profile", "parts", "--target", TARGET, "--target-dir"]).arg(&target);
        run(cargo.args(packages.iter().flat_map(|package| ["--package", package])))?;
        let made = target.join(TARGET).join("parts");
        Ok(packages.iter().map(|package| made.join(format!("lib{}.a", package.replace('-', "_")))).collect())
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
        let (path, library) = (folder.join("at-0").join(name), Some(library.to_owned()));
        Ok(Linked { name: name.to_owned(), path, library, program, other })
    }
}
