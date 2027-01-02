// SPDX-License-Identifier: GPL-3.0-only

//! Stands in for the linker. A program that has no piece is linked as it would be without this.

use std::env;
use std::error::Error;
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::thread;

use oxiflipper_hash::sha256;
use oxiflipper_modules::{Build, header};
use oxiflipper_pack::{PIECE, PIECES_BUILD, Pieces, Workspace, number, numbers};

use crate::base::{Base, Region, regions};
use crate::given::Given;
use crate::index_of;
use crate::piece::{From, Made, Piece, RECORD, lines, past_the_gate, record, twice};
use crate::whole::Whole;

/// So many pieces are linked beside each other. The linker reads all of the firmware for each, which takes memory.
const AT_ONCE: usize = 4;
/// Before the numbers of a record are the address and the length of its name.
const AFTER_NAME: usize = 8;
/// Where to put the program that has the parts in its flash as well, for who wants it.
const ALL_IN: &str = "OXIFLIPPER_ALL_IN";
/// The size of `Head` in firmware/modules/src/entry.rs. That of a piece is shorter.
const PART_HEAD: usize = 24;

pub fn link(
    workspace: &Workspace,
    linker: PathBuf,
    is_quick: bool,
    args: impl Iterator<Item = OsString>,
) -> Result<ExitCode, Box<dyn Error>> {
    let given = Given::new(linker, args)?;
    let pieces = Pieces::of(&given.out);
    pieces.forget()?;
    let scratch = given.out.with_extension("made");
    fs::create_dir_all(&scratch)?;
    let wrong = made(workspace, given, is_quick, &pieces, &scratch);
    fs::remove_dir_all(&scratch)?;
    let wrong = wrong?;
    if wrong.is_empty() {
        return Ok(ExitCode::SUCCESS);
    }
    eprintln!("This is no cut:");
    wrong.iter().for_each(|line| eprintln!("- {line}"));
    Ok(ExitCode::FAILURE)
}

/// Gives what is wrong with its pieces, and then it made no program.
fn made(
    workspace: &Workspace,
    mut given: Given,
    is_quick: bool,
    pieces: &Pieces,
    scratch: &Path,
) -> Result<Vec<String>, Box<dyn Error>> {
    if is_quick {
        given = given.in_one(scratch.join("one.o"))?;
    }
    let whole = Whole::read(fs::read(&given.main)?)?;
    if whole.names(PIECE).next().is_none() {
        eprint!("{}", given.link(&given.main, &given.out, &[])?);
        return Ok(Vec::new());
    }
    let wrong = cut(workspace, &given, &whole, pieces, scratch, is_quick)?;
    if wrong.is_empty() {
        let folder = pieces.folder().canonicalize()?;
        fs::write(index_of(workspace, &given.out)?, folder.to_str().ok_or("a path is no text")?)?;
    }
    Ok(wrong)
}

/// The firmware as it would be with the parts of its areas in the flash, for who counts what only these lead to, and beside
/// it the one that has none of them, also when something is wrong with a piece.
fn with_parts(given: &Given, whole: &Whole, scratch: &Path, into: &Path) -> Result<(), Box<dyn Error>> {
    let all = whole.names(PIECE).map(|name| format!("{name}{PIECE}"));
    let parts = all.filter(|name| whole.bytes_of(name).is_some_and(|head| head.len() == PART_HEAD));
    let heads: Vec<_> = parts.map(|name| format!("--undefined={name}")).collect();
    given.link(&scratch.join("base.o"), into, &heads.iter().map(String::as_str).collect::<Vec<_>>())?;
    fs::copy(scratch.join("base"), into.with_extension("base"))?;
    Ok(())
}

/// The same for a program that has some.
fn cut(
    workspace: &Workspace,
    given: &Given,
    whole: &Whole,
    beside: &Pieces,
    scratch: &Path,
    is_quick: bool,
) -> Result<Vec<String>, Box<dyn Error>> {
    let base = Base::link(given, whole, &scratch.join("base"))?;
    beside.begin(&whole.beside(&base.places, &base.others), given.libraries())?;
    if let Some(into) = env::var_os(ALL_IN) {
        with_parts(given, whole, scratch, Path::new(&into))?;
    }
    let (pieces, unused) = Piece::all(whole, &base)?;
    // A quick one does not say of which file its code is.
    let lines = if is_quick { None } else { Some(lines(&pieces, whole, workspace)?) };
    let from = From { workspace, linker: &given.linker, whole, base: &base, beside, lines: lines.as_deref() };
    let mut wrong = past_the_gate(&pieces, &from);
    let mut made = Vec::new();
    let make = |piece: &Piece| piece.make(&from, &pieces, scratch).map_err(|why| format!("{}: {why}", piece.name));
    for some in pieces.chunks(AT_ONCE) {
        let ends: Vec<_> = thread::scope(|scope| {
            let threads: Vec<_> = some.iter().map(|piece| scope.spawn(|| make(piece))).collect();
            threads.into_iter().map(|thread| thread.join().map_err(|_| "a piece was not made to its end")).collect()
        });
        for end in ends {
            match end?? {
                Ok(one) => made.push(one),
                Err(why) => wrong.extend(why),
            }
        }
    }
    if wrong.is_empty() {
        finish(given, &from, &mut made, scratch)?;
        beside.keep_table(&table(&pieces, &made, &unused, whole))?;
    }
    Ok(wrong)
}

/// Writes the files of the pieces, and links the firmware again with what it has to know of them.
fn finish(given: &Given, from: &From<'_>, made: &mut [Made], scratch: &Path) -> Result<(), Box<dyn Error>> {
    let From { whole, base, beside, .. } = *from;
    // A piece calls addresses of this one firmware, so its bytes count as much as those of the pieces.
    let firmware = regions(&base.bytes)?;
    let firmware: Vec<_> = firmware.iter().map(|region| &*region.bytes).collect();
    let hashes: Vec<_> =
        core::iter::once(sha256(&firmware)).chain(made.iter().map(|one| sha256(&[&one.body]))).collect();
    let build = Build::of(&hashes, []);
    let mut filled = Vec::new();
    if base.others.contains_key(PIECES_BUILD) {
        filled.push((PIECES_BUILD.to_owned(), 0, build.0.to_vec()));
    }
    for Made { part, body, .. } in made {
        part.file = [&header(build, numbers()?)[..], body].concat();
        part.hash = sha256(&[&part.file]);
        beside.keep(&part.name, &part.file)?;
        filled.push((format!("{}{RECORD}", part.name), AFTER_NAME, record(part)?));
    }
    let object = scratch.join("filled.o");
    fs::write(&object, whole.filled(&filled)?)?;
    given.link(&object, &given.out, &[])?;
    look_again(base, &fs::read(&given.out)?, &filled)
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

/// For who made them: what each takes, and who asks for it.
fn table(pieces: &[Piece], made: &[Made], unused: &[String], whole: &Whole) -> String {
    let mut table = "| Piece | File | Code | Constants | Errand | Functions that it calls | Asked for by |\n\
                     | --- | --- | --- | --- | --- | --- | --- |\n"
        .to_owned();
    for (piece, Made { part, calls, .. }) in pieces.iter().zip(made) {
        let [code, fixed, _] = part.sizes;
        let numbers = [part.length() as u64, code, fixed, part.work.into(), *calls as u64].map(number).join(" | ");
        let gates: Vec<_> = piece.gates.iter().map(|gate| format!("`{gate}`")).collect();
        table += &format!("| {} | {numbers} | {} |\n", piece.name, gates.join(", "));
    }
    for (one, other, both) in twice(pieces, whole) {
        table += &format!("\n{one} and {other} both have {} bytes.\n", number(both));
    }
    for name in unused {
        table += &format!("\nNobody asks for {name}, so there is none.\n");
    }
    table
}
