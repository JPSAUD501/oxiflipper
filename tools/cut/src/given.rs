// SPDX-License-Identifier: GPL-3.0-only

//! What the compiler gave to the linker. This program stands in for the linker while cargo builds: it has the real one do
//! its work, and keeps what that was given, because the compiler deletes it right after.

use std::env;
use std::error::Error;
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

use object::{Object, ObjectSection};
use oxiflipper_pack::hex;

/// Where [`stand_in`] writes down which program was made of what. It is only set while cargo builds for this.
pub const INDEX: &str = "OXIFLIPPER_CUT_INDEX";
/// The real linker.
pub const LINKER: &str = "OXIFLIPPER_CUT_LINKER";

/// Everything that a program was linked from.
pub struct Given {
    /// For the linker, in its order, with [`Given::main`] where that goes.
    args: Vec<String>,
    /// The one object that has all of the program.
    pub main: PathBuf,
    /// Where the linker ran.
    here: PathBuf,
}

/// Links as it was asked to, and keeps the objects beside the program. They are found again by the number that the linker
/// gives each program, because cargo does not link one again that it has already.
pub fn stand_in(index: &Path) -> Result<ExitCode, Box<dyn Error>> {
    let args: Vec<OsString> = env::args_os().skip(1).collect();
    let status = Command::new(env::var_os(LINKER).ok_or("nobody said which linker")?).args(&args).status()?;
    if !status.success() {
        return Ok(ExitCode::FAILURE);
    }
    let args = args.into_iter().map(|arg| arg.into_string().map_err(|_| "a path is no text"));
    let mut args = args.collect::<Result<Vec<_>, _>>()?;
    let out = PathBuf::from(after(&args, "-o")?);
    let kept = out.with_extension("linked");
    if kept.exists() {
        fs::remove_dir_all(&kept)?;
    }
    fs::create_dir_all(&kept)?;
    for (number, arg) in args.iter_mut().enumerate().filter(|(_, arg)| arg.ends_with(".o")) {
        let copy = kept.join(format!("{number}.o"));
        fs::copy(&*arg, &copy)?;
        *arg = copy.display().to_string();
    }
    fs::write(kept.join("args"), args.join("\n"))?;
    fs::write(kept.join("here"), env::current_dir()?.display().to_string())?;
    fs::create_dir_all(index)?;
    fs::write(index.join(number_of(&fs::read(&out)?)?), kept.canonicalize()?.display().to_string())?;
    Ok(ExitCode::SUCCESS)
}

impl Given {
    /// What this program was made of.
    pub fn of(program: &[u8], index: &Path) -> Result<Self, Box<dyn Error>> {
        let folder = index.join(number_of(program)?);
        let kept = PathBuf::from(fs::read_to_string(folder).map_err(|_| "what it was linked from is not there")?);
        let args: Vec<_> = fs::read_to_string(kept.join("args"))?.lines().map(str::to_owned).collect();
        let objects = args.iter().filter(|arg| arg.ends_with(".o"));
        // The other one only has the names of what the compiler wants to keep.
        let main = objects.max_by_key(|path| fs::metadata(path).map_or(0, |about| about.len()));
        let main = PathBuf::from(main.ok_or("it was made of nothing")?);
        Ok(Self { args, main, here: fs::read_to_string(kept.join("here"))?.into() })
    }

    /// The libraries, which have what the compiler calls by itself.
    pub fn libraries(&self) -> impl Iterator<Item = &str> {
        self.args.iter().map(String::as_str).filter(|arg| arg.ends_with(".rlib"))
    }

    /// Links it again, with another main object, and gives what the linker said.
    pub fn link(&self, linker: &Path, main: &Path, into: &Path, more: &[&str]) -> Result<String, Box<dyn Error>> {
        let (main, own) = (main.display().to_string(), self.main.display().to_string());
        let mut args: Vec<_> =
            self.args.iter().map(|arg| if *arg == own { main.clone() } else { arg.clone() }).collect();
        let at = args.iter().position(|arg| arg == "-o").ok_or("nobody said where it goes")?;
        *args.get_mut(at + 1).ok_or("nobody said where it goes")? = into.display().to_string();
        let answer = Command::new(linker).current_dir(&self.here).args(args).args(more).output()?;
        let said = String::from_utf8_lossy(&answer.stdout) + String::from_utf8_lossy(&answer.stderr);
        if answer.status.success() { Ok(said.into_owned()) } else { Err(format!("the linker: {said}").into()) }
    }
}

fn after<'a>(args: &'a [String], name: &str) -> Result<&'a str, String> {
    let at = args.iter().position(|arg| arg == name).ok_or_else(|| format!("the linker got no {name}"))?;
    args.get(at + 1).map(String::as_str).ok_or_else(|| format!("nothing comes after {name}"))
}

/// The number that tells a program from all others.
fn number_of(program: &[u8]) -> Result<String, Box<dyn Error>> {
    let file = object::File::parse(program)?;
    let note = file.section_by_name(".build_id").ok_or("the program has no number")?;
    Ok(hex(note.data()?))
}
