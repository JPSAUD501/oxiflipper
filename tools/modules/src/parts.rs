// SPDX-License-Identifier: GPL-3.0-only

//! The parts of the firmware that are on the card. All of them are compiled at once, into one static library, and each is
//! linked from that by its own name. So a part has nothing of another one, the slow half of the work is done once however
//! many there are, and their list is only in `firmware/modules/src/lib.rs`.

use std::{
    env,
    error::Error,
    ffi::OsString,
    fmt::Write as _,
    fs,
    path::{Path, PathBuf},
    process::Command,
    thread,
};

use object::{Object, ObjectSymbol, SymbolKind, read::archive::ArchiveFile};
use oxiflipper_hash::sha256;
use oxiflipper_modules::{Build, Version, header};

use crate::{Program, TARGET, Workspace, hex, run};

const PACKAGE: &str = "oxiflipper-firmware-modules";
/// How the name of each part ends, and that of nothing else in the library.
const END: &str = ".mod";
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
        let names = names(&fs::read(&library)?)?;
        let linker = Linker::find(self)?;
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
            let Part { name, file, hash, image, zeros, moves, work, .. } = &part;
            writeln!(manifest, "module {name} {} {image} {zeros} {moves} {work}", hex(hash))?;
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
        let into = self.parts_folder().join("described").join(name.trim_end_matches(END));
        Linker::find(self)?.link(name, &self.library()?, 0, &into, &[])?;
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

/// The parts that are in the library.
fn names(library: &[u8]) -> Result<Vec<String>, Box<dyn Error>> {
    let mut names = Vec::new();
    for member in ArchiveFile::parse(library)?.members() {
        // Not every member is a program.
        let Ok(file) = object::File::parse(member?.data(library)?) else { continue };
        let heads = file.symbols().filter(|symbol| symbol.is_definition() && symbol.kind() == SymbolKind::Data);
        names.extend(heads.filter_map(|head| head.name().ok()).filter(|name| name.ends_with(END)).map(str::to_owned));
    }
    names.sort();
    Ok(names)
}

/// The one that comes with the compiler, and that links the firmware too.
struct Linker {
    program: PathBuf,
    script: String,
}

impl Linker {
    fn find(workspace: &Workspace) -> Result<Self, Box<dyn Error>> {
        let ask = |arguments: &[&str]| -> Result<String, Box<dyn Error>> {
            let rustc = env::var_os("RUSTC").unwrap_or("rustc".into());
            let answer = Command::new(rustc).current_dir(&workspace.root).args(arguments).output()?;
            Ok(String::from_utf8(answer.stdout)?)
        };
        let about = ask(&["-vV"])?;
        let host = about.lines().find_map(|line| line.strip_prefix("host: "));
        let host = host.ok_or("rustc does not say where it runs")?;
        let home = ask(&["--print", "sysroot"])?;
        let program = Path::new(home.trim()).join("lib/rustlib").join(host).join("bin/rust-lld");
        let script = fs::read_to_string(workspace.root.join("firmware/modules/module.x"))?;
        Ok(Self { program, script })
    }

    fn link(&self, name: &str, library: &Path, base: u32, into: &Path, more: &[&str]) -> Result<(), Box<dyn Error>> {
        fs::create_dir_all(into.parent().ok_or("it has no folder")?)?;
        let script = into.with_extension("x");
        fs::write(&script, self.script.replace("PART", name))?;
        let mut with_script = OsString::from("-T");
        with_script.push(&script);
        let mut linker = Command::new(&self.program);
        linker.args(["-flavor", "gnu", "--gc-sections", "--icf=all", "--emit-relocs"]).args(more);
        run(linker.arg(format!("--defsym=_base={base}")).arg(with_script).arg("-o").arg(into).arg(library))
    }

    /// One part, still without its header, and what comes after that.
    fn part(&self, name: &str, library: &Path, folder: &Path) -> Result<(Part, Vec<u8>), String> {
        let read = |base: u32| -> Result<Program, Box<dyn Error>> {
            let into = folder.join(format!("at-{base:x}")).join(name.trim_end_matches(END));
            self.link(name, library, base, &into, &["--strip-debug"])?;
            Ok(Program::read(&fs::read(into)?, &[base])?)
        };
        let both = read(0).and_then(|program| Ok((program, read(ELSEWHERE)?)));
        let (program, other) = both.map_err(|why| why.to_string())?;
        let placed = program.place(&[0], 0)?;
        if program != other || placed.moved(ELSEWHERE)? != program.place(&[0], ELSEWHERE)?.image {
            return Err("it is not what the linker makes of it when it is moved".into());
        }
        let work = placed.image.first_chunk().ok_or("there is nothing in it")?;
        let body = [&placed.image[..], &placed.moves].concat();
        let part = Part {
            name: name.to_owned(),
            file: Vec::new(),
            hash: [0; 32],
            image: placed.image.len(),
            zeros: program.pieces[0].zeros,
            moves: placed.moves.len(),
            work: u32::from_le_bytes(*work),
            sizes: program.pieces[0].sizes,
        };
        Ok((part, body))
    }
}

fn write(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let is_same = fs::read(path).is_ok_and(|old| old == bytes);
    if is_same { Ok(()) } else { fs::write(path, bytes) }
}
