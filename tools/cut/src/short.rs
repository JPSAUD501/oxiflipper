// SPDX-License-Identifier: GPL-3.0-only

//! Gives a program calls of two bytes: see docs/architecture/short-calls.md. The compiler writes what it made as assembler
//! text too, in which no jump has a length yet. There a `bl` becomes an `svc` or an `udf` with the number of the function,
//! and the compiler makes the object from that text again. So every branch, every table and every line of the source fits by
//! itself, and nothing here counts bytes.

use std::collections::{BTreeSet, HashSet};
use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use object::elf::STT_FUNC;
use oxiflipper_compiler::TARGET;
use oxiflipper_pack::Workspace;

use crate::base::Base;
use crate::common::{self, SHARED, TABLE};
use crate::given::Given;
use crate::whole::Whole;

/// Who keeps its long calls because a short one takes too long, by how its name begins.
const QUICK: &str = include_str!("quick-callers.txt");
/// The handlers by the name of their table.
const HANDLERS: [&str; 2] = ["__EXCEPTIONS", "__INTERRUPTS"];
/// The interrupt that runs the tasks.
const TASKS: &str = "LCD";
/// Where that begins.
const RAM: u32 = 0x2000_0000;

/// Makes the object again with short calls, and gives where that is. A program without their handlers has none.
pub fn calls(
    workspace: &Workspace,
    given: &Given,
    whole: &Whole,
    scratch: &Path,
) -> Result<Option<PathBuf>, Box<dyn Error>> {
    let source = given.out.with_extension("s");
    // Whoever asks for the table has the handlers.
    if !source.exists() || !whole.asked().any(|name| name == TABLE) {
        return Ok(None);
    }
    let text = fs::read_to_string(&source)?;
    // It is larger than all else that is left of a build, and nobody reads it again.
    fs::write(&source, "")?;

    // What LLVM moved out of functions has another name in the object that it made beside this, so this one is of the text.
    let long = scratch.join("long.s");
    fs::write(&long, without_debug(&text))?;
    let whole = Whole::read(fs::read(assembled(workspace, &long)?)?)?;
    // It may not fit yet.
    let base = Base::link(given, &whole, &scratch.join("long"), &["--noinhibit-exec"])?;
    let keep = keep(&whole, &base);
    let short = scratch.join("short.s");
    fs::write(&short, common::shorten(&text, &whole, &base, &keep))?;
    assembled(workspace, &short).map(Some)
}

/// The sections whose calls stay as they are: what can run while a fault is handled, when there is no other one; what an
/// interrupt runs; and what is asked for so often that it would be seen.
fn keep(whole: &Whole, base: &Base) -> BTreeSet<usize> {
    let handlers = HANDLERS.iter().filter_map(|table| whole.sections.get(&whole.with(table)?));
    let handlers = handlers.flat_map(|table| &table.leads_to).copied();
    let tasks = whole.with(TASKS);
    // The linker script says who answers to a name that nobody has, such as that of a panic. Nothing in the object leads there.
    let others = whole.asked().filter_map(|name| base.others.get(name));
    let answers: HashSet<_> = others.filter(|place| place.kind == STT_FUNC.0).map(|place| place.address & !1).collect();
    let answers =
        base.places.iter().filter(|(_, address)| answers.contains(&(**address & !1))).map(|(index, _)| *index);
    let mut keep = whole.led_to(handlers.filter(|handler| Some(*handler) != tasks).chain(answers), |_| true);
    // What is in the RAM has to run while the flash does not answer.
    keep.extend(base.places.iter().filter(|(_, address)| **address >= RAM).map(|(section, _)| *section));
    keep.extend(whole.with("Reset"));
    let quick = whole.sections.iter().filter(|(_, section)| is_quick(&section.label));
    let quick: Vec<_> = quick.map(|(index, _)| *index).collect();
    // What LLVM moved out of one runs as often, and has no name that lasts.
    let is_shared = |index| whole.sections.get(&index).is_some_and(|section| section.label.starts_with(SHARED));
    let led_to = quick.iter().filter_map(|index| whole.sections.get(index)).flat_map(|section| &section.leads_to);
    keep.extend(whole.led_to(led_to.copied(), is_shared));
    keep.extend(quick);
    keep
}

/// Whether a function is in the list: its path begins like one of the lines. There `*` is for whatever is there, and at the
/// start for the program, which has another name in each example.
fn is_quick(label: &str) -> bool {
    let path = label.trim_start_matches(['<', '&']).trim_start_matches("mut ");
    let here = path.split_once("::").map(|(_, path)| path);
    QUICK.lines().filter(|line| !line.is_empty() && !line.starts_with('#')).any(|line| {
        let (path, line) = match line.strip_prefix("*::") {
            Some(line) => (here, line),
            None => (Some(path), line),
        };
        let mut parts = line.split('*');
        let rest = parts.next().and_then(|first| path?.strip_prefix(first));
        parts.try_fold(rest, |rest, part| Some(rest?.split_once(part).map(|(_, rest)| rest))).flatten().is_some()
    })
}

/// The text without what is only for a debugger, which is most of it.
fn without_debug(text: &str) -> String {
    let mut is_debug = false;
    let lines = text.lines().filter(|line| {
        if let Some(section) = line.strip_prefix("\t.section\t") {
            is_debug = section.starts_with(".debug_");
        }
        !is_debug && !line.starts_with("\t.loc\t")
    });
    lines.fold(String::new(), |all, line| all + line + "\n")
}

/// Makes the object of a text, beside it. The compiler is an assembler too, and the one that made the text knows all that is
/// in it.
fn assembled(workspace: &Workspace, source: &Path) -> Result<PathBuf, Box<dyn Error>> {
    let source = source.canonicalize()?;
    let (around, object) = (source.with_extension("rs"), source.with_extension("o"));
    let text = format!("#![no_std]\n#![no_main]\ncore::arch::global_asm!(include_str!({source:?}), options(raw));\n");
    fs::write(&around, text)?;
    let mut rustc = Command::new("rustc");
    rustc.current_dir(&workspace.root).args(["--target", TARGET, "--crate-type", "lib", "--emit", "obj"]);
    rustc.args(["-C", "panic=abort", "-C", "codegen-units=1", "-C", "debuginfo=0", "-o"]).arg(&object).arg(around);
    let answer = rustc.output()?;
    if !answer.status.success() {
        return Err(format!("nobody can read {source:?}: {}", String::from_utf8_lossy(&answer.stderr)).into());
    }
    Ok(object)
}
