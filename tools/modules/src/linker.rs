// SPDX-License-Identifier: GPL-3.0-only

//! Many programs out of one static library. All of them are compiled at once, and each is linked from there by its own
//! name. So the slow half of the work is done once however many there are.

use std::{
    error::Error,
    ffi::OsString,
    fs,
    path::{Path, PathBuf},
    process::Command,
};

use object::{Object, ObjectSymbol, SymbolKind, read::archive::ArchiveFile};

use crate::{Workspace, run};

/// The names in a library that have this end, without it.
pub fn names(library: &[u8], end: &str) -> Result<Vec<String>, Box<dyn Error>> {
    let mut names = Vec::new();
    for member in ArchiveFile::parse(library)?.members() {
        // Not every member is a program.
        let Ok(file) = object::File::parse(member?.data(library)?) else { continue };
        // A part starts with its head, and an app with its code.
        let is_start = |symbol: &object::Symbol<'_, '_>| {
            symbol.is_definition() && [SymbolKind::Text, SymbolKind::Data].contains(&symbol.kind())
        };
        let starts = file.symbols().filter(is_start);
        names.extend(starts.filter_map(|start| start.name().ok()?.strip_suffix(end).map(str::to_owned)));
    }
    names.sort();
    Ok(names)
}

/// The one that comes with the compiler, and that links the firmware too.
pub struct Linker {
    program: PathBuf,
    script: &'static str,
}

impl Linker {
    /// The script has NAME wherever the name of the program goes.
    pub fn new(program: PathBuf, script: &'static str) -> Self {
        Self { program, script }
    }

    pub fn find(workspace: &Workspace, script: &'static str) -> Result<Self, Box<dyn Error>> {
        Ok(Self::new(Self::program(workspace)?, script))
    }

    /// Where it is.
    pub fn program(workspace: &Workspace) -> Result<PathBuf, Box<dyn Error>> {
        let ask = |arguments: &[&str]| -> Result<String, Box<dyn Error>> {
            let answer = workspace.rustc().args(arguments).output()?;
            Ok(String::from_utf8(answer.stdout)?)
        };
        let about = ask(&["-vV"])?;
        let host = about.lines().find_map(|line| line.strip_prefix("host: "));
        let host = host.ok_or("rustc does not say where it runs")?;
        let home = ask(&["--print", "sysroot"])?;
        Ok(Path::new(home.trim()).join("lib/rustlib").join(host).join("bin/rust-lld"))
    }

    /// `starts` are the places that the script leaves open, and `more` is for the linker.
    pub fn link(
        &self,
        name: &str,
        library: &Path,
        starts: &[(&str, u32)],
        into: &Path,
        more: &[&str],
    ) -> Result<(), Box<dyn Error>> {
        fs::create_dir_all(into.parent().ok_or("it has no folder")?)?;
        let script = into.with_extension("x");
        fs::write(&script, self.script.replace("NAME", name))?;
        let mut with_script = OsString::from("-T");
        with_script.push(&script);
        let mut linker = Command::new(&self.program);
        linker.args(["-flavor", "gnu", "--gc-sections", "--icf=all", "--emit-relocs"]).args(more);
        linker.args(starts.iter().map(|(name, start)| format!("--defsym={name}={start}")));
        run(linker.arg(with_script).arg("-o").arg(into).arg(library))
    }
}
