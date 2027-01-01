// SPDX-License-Identifier: GPL-3.0-only

//! Makes the firmware and its pieces. A piece is code that is seldom needed and never without a card, so it is there and not
//! in the flash: see docs/architecture/pieces.md. The whole program is compiled once, and then linked in two kinds: the
//! firmware, which leads to no piece, and each piece, which calls the firmware where that is.
//!
//! ```sh
//! cargo cut --bin oxiflipper        # what comes here is for `cargo rustc`
//! cargo cut --example theme_test
//! cargo cut --whole                 # the finished firmware, only to count: see `cargo budget --whole`
//! ```
//!
//! What it makes is in `target/cut/NAME`: the program, and in `card` what goes on the card with it. It fails when the
//! firmware has code of a piece, when a piece writes to a `static`, and when one has code of another.

mod base;
mod given;
mod piece;
mod whole;

use std::env;
use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use oxiflipper_hash::sha256;
use oxiflipper_modules::{Build, FOLDER, header};
use oxiflipper_pack::{Linker, TARGET, Workspace, number, numbers, run};

use base::{Base, Region, flash, regions};
use given::{Given, INDEX, LINKER};
use piece::{From, Made, Piece, RECORD, past_the_gate, record, twice};
use whole::Whole;

const PACKAGE: &str = "oxiflipper-firmware";
/// How the firmware calls the number of its build.
const BUILD: &str = "pieces.build";
/// Before the numbers of a record are the address and the length of its name.
const AFTER_NAME: usize = 8;

fn main() -> Result<ExitCode, Box<dyn Error>> {
    if let Some(index) = env::var_os(INDEX) {
        return given::stand_in(Path::new(&index));
    }
    let workspace = Workspace::find()?;
    let (program, folder) = build(&workspace, env::args().skip(1).collect())?;
    cut(&workspace, &program, &folder)
}

/// Has cargo make the program, with this one in the place of the linker. It gives where the program is, and where what is
/// made of it goes.
fn build(workspace: &Workspace, mut args: Vec<String>) -> Result<(PathBuf, PathBuf), Box<dyn Error>> {
    let all = workspace.root.join("target/cut");
    let target = all.join("build");
    let mut cargo = workspace.cargo();
    cargo.args(["rustc", "--locked", "--release", "--target", TARGET, "--package", PACKAGE]);
    // What is built on the way is the same as for the firmware.
    cargo.env("CARGO_BUILD_BUILD_DIR", workspace.root.join("target")).arg("--target-dir").arg(&target);
    if args == ["--whole"] {
        workspace.parts()?;
        cargo.env("OXIFLIPPER_MODULES", workspace.parts_folder());
        cargo.env("OXIFLIPPER_OVERSIZED", "1").env("SOURCE_DATE_EPOCH", "0");
        args = ["--example", "whole", "--features", "begun,apps,scripts"].map(str::to_owned).into();
    }
    let named = args.windows(2).find_map(|words| match words {
        [kind, name] if kind == "--example" => Some((format!("examples/{name}"), name.clone())),
        [kind, name] if kind == "--bin" => Some((name.clone(), name.clone())),
        _ => None,
    });
    let (path, name) = named.ok_or("say --bin or --example and its name")?;
    cargo.env(INDEX, all.join("index")).env(LINKER, Linker::program(workspace)?);
    let mut linker = std::ffi::OsString::from("linker=");
    linker.push(env::current_exe()?);
    run(cargo.args(args).args(["--", "-C"]).arg(linker))?;
    Ok((target.join(TARGET).join("release").join(path), all.join(name)))
}

fn cut(workspace: &Workspace, program: &Path, folder: &Path) -> Result<ExitCode, Box<dyn Error>> {
    let given = Given::of(&fs::read(program)?, &workspace.root.join("target/cut/index"))?;
    let whole = Whole::read(fs::read(&given.main)?)?;
    if folder.exists() {
        fs::remove_dir_all(folder)?;
    }
    let scratch = folder.join("made");
    fs::create_dir_all(&scratch)?;
    let linker = Linker::program(workspace)?;
    let base = Base::link(&given, &linker, &whole, &scratch.join("base"))?;
    let from = From { workspace, given: &given, whole: &whole, base: &base };
    let (pieces, unused) = Piece::all(&whole, &base)?;
    for name in unused {
        println!("{name}: nobody asks for it, so it is not made");
    }

    let mut wrong = past_the_gate(&pieces, &from)?;
    let mut made = Vec::new();
    for piece in &pieces {
        match piece.make(&from, &pieces, &scratch, &mut wrong) {
            Ok(one) => made.push(one),
            Err(why) if wrong.is_empty() => return Err(format!("{}: {why}", piece.name).into()),
            Err(_) => {}
        }
    }
    if !wrong.is_empty() {
        println!("\n### This is no cut\n");
        wrong.iter().for_each(|line| println!("- {line}"));
        return Ok(ExitCode::FAILURE);
    }

    let finished = finish(&from, &linker, &mut made, folder)?;
    println!("{}", table(&pieces, &made));
    for (one, other, both) in twice(&pieces, &whole) {
        println!("{one} and {other} both have {} bytes", number(both));
    }
    let names: Vec<_> = pieces.iter().map(|piece| format!("--undefined={}", piece.name)).collect();
    let uncut = scratch.join("uncut");
    given.link(&linker, &given.main, &uncut, &names.iter().map(String::as_str).collect::<Vec<_>>())?;
    let (with, without) = (flash(&fs::read(uncut)?)?, flash(&fs::read(&finished)?)?);
    println!(
        "\n{}: {} bytes of flash, which is {} less than with its pieces in it",
        finished.display(),
        number(without),
        number(with - without)
    );
    Ok(ExitCode::SUCCESS)
}

/// Writes the files of the pieces, and links the firmware again with what it has to know of them.
fn finish(from: &From<'_>, linker: &Path, made: &mut [Made], folder: &Path) -> Result<PathBuf, Box<dyn Error>> {
    let From { given, whole, base, .. } = *from;
    // A piece calls addresses of this one firmware, so its bytes count as much as those of the pieces.
    let firmware = regions(&base.bytes)?;
    let firmware: Vec<_> = firmware.iter().map(|region| &*region.bytes).collect();
    let hashes: Vec<_> =
        core::iter::once(sha256(&firmware)).chain(made.iter().map(|one| sha256(&[&one.body]))).collect();
    let build = Build::of(&hashes, []);
    let card = folder.join("card").join(FOLDER);
    fs::create_dir_all(&card)?;
    let mut filled = vec![(BUILD.to_owned(), 0, build.0.to_vec())];
    for Made { part, body, .. } in &mut *made {
        part.file = [&header(build, numbers()?)[..], body].concat();
        part.hash = sha256(&[&part.file]);
        fs::write(card.join(&part.name), &part.file)?;
        filled.push((format!("{}{RECORD}", part.name), AFTER_NAME, record(part)?));
    }
    if made.is_empty() {
        filled.clear();
    }
    let object = folder.join("made/filled.o");
    fs::write(&object, whole.filled(&filled)?)?;
    let finished = folder.join(folder.file_name().ok_or("it has no name")?);
    given.link(linker, &object, &finished, &[])?;
    look_again(base, &fs::read(&finished)?, &filled)?;
    Ok(finished)
}

/// The pieces were linked against the one before. So this has to be the same, but for what was filled in.
fn look_again(base: &Base, finished: &[u8], filled: &[(String, usize, Vec<u8>)]) -> Result<(), Box<dyn Error>> {
    let (before, after) = (regions(&base.bytes)?, regions(finished)?);
    if before.len() != after.len() {
        return Err("the firmware has other regions now".into());
    }
    for (Region { name, at, bytes: mut old }, now) in before.into_iter().zip(after) {
        for (symbol, from, bytes) in filled {
            let place = base.others.get(symbol).ok_or_else(|| format!("{symbol} is not in the firmware"))?;
            let start = place.address.checked_sub(at).map(|start| start as usize + from);
            if let Some(place) = start.and_then(|start| old.get_mut(start..start + bytes.len())) {
                place.copy_from_slice(bytes);
            }
        }
        // That one is made from all the others.
        if at != now.at || old != now.bytes && name != ".build_id" {
            return Err(format!("{name} is another one since the firmware knows its pieces").into());
        }
    }
    Ok(())
}

fn table(pieces: &[Piece], made: &[Made]) -> String {
    let mut table = format!("{:24} {:>7} {:>7} {:>7} {:>7} {:>7}\n", "", "code", "fixed", "moves", "errand", "calls");
    for (piece, Made { part, calls, .. }) in pieces.iter().zip(made) {
        let [code, fixed, _] = part.sizes;
        let (moves, work) = (part.moves, part.work);
        table += &format!("{:24} {code:7} {fixed:7} {moves:7} {work:7} {calls:7}\n", piece.name);
        for gate in &piece.gates {
            table += &format!("  asked for by {gate}\n");
        }
    }
    table
}
