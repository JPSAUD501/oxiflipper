// SPDX-License-Identifier: GPL-3.0-only

//! Makes the firmware and its pieces. A piece is code that is seldom needed and never without a card, so it is there and not
//! in the flash: see docs/architecture/pieces.md. The whole program is compiled once, and then linked in two kinds: the
//! firmware, which leads to no piece, and each piece, which calls the firmware where that is.
//!
//! ```sh
//! cargo firmware                         # what comes here is for `cargo rustc`
//! cargo firmware --example theme_test
//! cargo firmware --quick --example theme_test    # for a trial in the emulator: seconds after a change
//! ```
//!
//! The program is where cargo always puts it, and its pieces are beside it, in a folder with its name and `.pieces`. It fails
//! when the firmware has code of a piece, when a piece writes to a `static`, and when one has code of another.
//!
//! Cargo calls this program as the linker, so what is linked already is not linked again.
//!
//! What `--quick` makes has the profile `any-size`. It is larger and slower than what people get, and nobody looks whether the
//! firmware has code of a piece. So it says whether something works, and never how large it is or how long it takes.

mod base;
mod common;
mod cut;
mod given;
mod piece;
mod short;
mod text;
mod whole;

use std::env;
use std::error::Error;
use std::ffi::OsString;
use std::fs;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{ExitCode, Stdio};

use object::Object;
use oxiflipper_compiler::for_chip;
use oxiflipper_pack::{Linker, Pieces, Workspace, hex};
use serde_json::Value;

const PACKAGE: &str = "oxiflipper-firmware";
/// The real linker. It is only set while cargo builds for this.
const LINKER: &str = "OXIFLIPPER_CUT_LINKER";
/// Where cargo finds this program when it links. Its name counts for the names in the firmware, so it is the same on every
/// computer: seen from the workspace, where the compiler runs.
const STAND_IN: &str = "target/cut/linker";
/// Asks for one that is made quickly, here and then for the linker.
const QUICK: &str = "--quick";
const IS_QUICK: &str = "OXIFLIPPER_CUT_QUICK";
/// Asks firmware/build.rs for more memory than the chip has.
const LARGE: &str = "OXIFLIPPER_LARGE_EXAMPLE";
/// A file for each program that has pieces, with where those are. It is named after the program itself, because cargo puts
/// that elsewhere once it is linked, and does not say where it was.
const INDEX: &str = "target/cut/index";

fn main() -> Result<ExitCode, Box<dyn Error>> {
    let workspace = Workspace::find()?;
    let args = env::args_os().skip(1);
    match env::var_os(LINKER) {
        // For the compiler, which says more than that.
        Some(linker) => {
            Ok(cut::link(&workspace, linker.into(), env::var_os(IS_QUICK).is_some(), args).unwrap_or_else(|why| {
                eprintln!("{why}");
                ExitCode::FAILURE
            }))
        }
        None => build(&workspace, args.collect()),
    }
}

fn build(workspace: &Workspace, mut args: Vec<OsString>) -> Result<ExitCode, Box<dyn Error>> {
    let all = args.len();
    args.retain(|arg| arg != QUICK);
    let is_quick = args.len() < all;
    let root = &workspace.root;
    fs::create_dir_all(root.join(INDEX))?;
    let (own, stand_in) = (env::current_exe()?, root.join(STAND_IN));
    if fs::read(&stand_in).ok() != Some(fs::read(&own)?) {
        let new = stand_in.with_extension("new");
        fs::copy(own, &new)?;
        fs::rename(new, &stand_in)?;
    }

    let mut cargo = workspace.cargo();
    for_chip(&mut cargo, root, "rustc");
    cargo.env(LINKER, Linker::program(workspace)?);
    if is_quick {
        cargo.env(IS_QUICK, "1");
        // It is larger and takes more of the stack than the chip has. Some ask for even more themselves.
        if env::var_os(LARGE).is_none() {
            cargo.env(LARGE, "quick");
        }
    }
    cargo.args(["--profile", if is_quick { "any-size" } else { "release" }, "--package", PACKAGE]).args(args);
    cargo.args(["--message-format", "json-render-diagnostics", "--", "-C", &format!("linker={STAND_IN}")]);
    if !is_quick {
        // For short.rs.
        cargo.arg("--emit=asm");
    }
    let mut cargo = cargo.stdout(Stdio::piped()).spawn()?;
    let mut program = None;
    for line in BufReader::new(cargo.stdout.take().ok_or("cargo says nothing")?).lines() {
        let said: Value = serde_json::from_str(&line?)?;
        program = said["executable"].as_str().map(PathBuf::from).or(program);
    }
    if !cargo.wait()?.success() {
        return Ok(ExitCode::FAILURE);
    }
    let program = program.ok_or("cargo made no program")?;

    let beside = Pieces::of(&program);
    match fs::read_to_string(index_of(workspace, &program)?) {
        Ok(folder) => {
            Pieces::at(folder.into()).bring_to(&beside)?;
            eprintln!("{}", beside.table());
        }
        Err(_) => beside.forget()?,
    }
    // An error when it has some, and nobody knows where.
    beside.files(&fs::read(&program)?)?;
    if is_quick {
        eprintln!("{}", program.display());
    }
    Ok(ExitCode::SUCCESS)
}

/// The file of this program in the [`INDEX`]. The linker gives each program a number that no other one has.
fn index_of(workspace: &Workspace, program: &Path) -> Result<PathBuf, Box<dyn Error>> {
    let program = fs::read(program)?;
    let number = object::File::parse(&*program)?.build_id()?.ok_or("the program has no number")?;
    Ok(workspace.root.join(INDEX).join(hex(number)))
}
