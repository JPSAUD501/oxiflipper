// SPDX-License-Identifier: GPL-3.0-only

//! What the compiler gave to the linker.

use std::error::Error;
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Everything that a program is linked from.
pub struct Given {
    linker: PathBuf,
    /// In the order of the linker, with [`Given::main`] and [`Given::out`] where they go.
    args: Vec<String>,
    /// The one object that has all of the program.
    pub main: PathBuf,
    /// Where the program goes.
    pub out: PathBuf,
}

impl Given {
    pub fn new(linker: PathBuf, args: impl Iterator<Item = OsString>) -> Result<Self, Box<dyn Error>> {
        let args = args.map(|arg| arg.into_string().map_err(|_| "a path is no text")).collect::<Result<Vec<_>, _>>()?;
        let at = args.iter().position(|arg| arg == "-o").ok_or("nobody said where it goes")?;
        let out = args.get(at + 1).ok_or("nobody said where it goes")?.into();
        let objects = args.iter().filter(|arg| arg.ends_with(".o"));
        // The other one only has the names of what the compiler wants to keep.
        let main = objects.max_by_key(|path| fs::metadata(path).map_or(0, |about| about.len()));
        let main = main.ok_or("it is made of nothing")?.into();
        Ok(Self { linker, args, main, out })
    }

    /// Has these in the program too, although nothing in it leads to them.
    pub fn keep<'a>(&mut self, names: impl Iterator<Item = &'a str>) {
        self.args.extend(names.map(|name| format!("--undefined={name}")));
    }

    /// The libraries, which have what the compiler calls by itself.
    pub fn libraries(&self) -> impl Iterator<Item = &str> {
        self.args.iter().map(String::as_str).filter(|arg| arg.ends_with(".rlib"))
    }

    /// Links it, maybe with another main object and to another place, and gives what the linker said.
    pub fn link(&self, main: &Path, into: &Path, more: &[&str]) -> Result<String, Box<dyn Error>> {
        let args = self.args.iter().map(|arg| match Path::new(arg) {
            path if path == self.main => main.as_os_str(),
            path if path == self.out => into.as_os_str(),
            _ => arg.as_ref(),
        });
        let answer = Command::new(&self.linker).args(args).args(more).output()?;
        let said = String::from_utf8_lossy(&answer.stdout) + String::from_utf8_lossy(&answer.stderr);
        if answer.status.success() {
            return Ok(said.into_owned());
        }
        // What it put together is not what went wrong.
        let about =
            |line: &&str| !["selected section", "  removing identical"].iter().any(|start| line.starts_with(start));
        let wrong: Vec<_> = said.lines().filter(about).collect();
        Err(wrong.join("\n").into())
    }
}
