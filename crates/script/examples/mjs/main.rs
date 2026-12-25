// SPDX-License-Identifier: GPL-3.0-only

//! Asks mJS, as `tools/mjs` builds it, and compares it with our engine. `tools/mjs/README.md` says how to use it.

mod generate;
#[path = "../../tests/shell/mod.rs"]
mod shell;

use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

use oxiflipper_golden::{Case, Golden, quote};
use shell::{Outcome, cases};

fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let words: Vec<&str> = arguments.iter().map(String::as_str).collect();
    match words[..] {
        ["run", path] => {
            let source = std::fs::read(path).expect("the file can be read");
            let near = |name: &str| std::fs::read(name).ok();
            print!("{}", shell::run(path, &source, &mut vec![0; 128 * 1024], &near));
            ExitCode::SUCCESS
        }
        ["record"] => {
            cases::TOPICS.iter().for_each(|topic| record(&Theirs::new(), topic));
            ExitCode::SUCCESS
        }
        ["generated", first, count] => {
            let (first, count): (u64, u64) = (first.parse().expect("a number"), count.parse().expect("a number"));
            compare(&Theirs::new(), (first..first + count).map(|seed| (seed.to_string(), generate::script(seed))))
        }
        ["compare", path] => {
            let scripts = cases::split(&std::fs::read_to_string(path).expect("the file can be read"));
            compare(&Theirs::new(), scripts.into_iter().map(|case| (case.name, case.source)))
        }
        _ => {
            eprintln!("run FILE | record | compare FILE | generated FIRST COUNT");
            ExitCode::FAILURE
        }
    }
}

/// mJS, in a folder of its own with the files that scripts load.
struct Theirs {
    program: PathBuf,
    folder: PathBuf,
}

impl Theirs {
    fn new() -> Self {
        let target = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/mjs");
        let program = target.join("mjs").canonicalize().expect("make -C tools/mjs builds it");
        let folder = target.join("scripts");
        std::fs::create_dir_all(&folder).expect("a folder can be made");
        for place in ["files", "momentum"] {
            for entry in std::fs::read_dir(cases::folder().join(place)).expect("the folder is there").flatten() {
                std::fs::copy(entry.path(), folder.join(entry.file_name())).expect("a file can be copied");
            }
        }
        Self { program, folder }
    }

    fn run(&self, source: &str) -> Outcome {
        std::fs::write(self.folder.join(cases::FILE), source).expect("a file can be written");
        let mut command = Command::new("timeout");
        let output = command.arg("5").arg(&self.program).arg(cases::FILE).current_dir(&self.folder).output();
        let output = output.expect("timeout is there");
        let printed = String::from_utf8_lossy(&output.stdout).into_owned();
        match output.status.code() {
            Some(0) => Outcome::of_mjs(&printed),
            Some(124) => Outcome { end: "(too long)".to_owned(), ..Outcome::default() },
            _ => Outcome { end: "(crash)".to_owned(), ..Outcome::default() },
        }
    }
}

fn record(theirs: &Theirs, topic: &str) {
    let mut golden = Golden::new(
        "What mJS does with crates/script/tests/scripts, as Momentum mntm-012 (e1784e7) has it.\n\
         Made by tools/mjs. Do not edit: its README says how to record it again.",
    );
    for script in cases::read(topic) {
        let mut case = Case::new(script.name);
        case.add("output", quote(theirs.run(&script.source).to_string().as_bytes()));
        golden.add(case);
    }
    let path = oxiflipper_golden::folder().join("script").join(topic).with_extension("golden");
    std::fs::create_dir_all(path.parent().expect("a folder")).expect("a folder can be made");
    std::fs::write(path, golden.to_string()).expect("a file can be written");
}

fn compare(theirs: &Theirs, scripts: impl Iterator<Item = (String, String)>) -> ExitCode {
    let (mut whole, mut stopped, mut elsewhere, mut different) = (0, 0, 0, 0);
    for (name, source) in scripts {
        let (there, here) = (theirs.run(&source), cases::run_ours(&source));
        if (&there.printed, &there.end) == (&here.printed, &here.end) && there.trace != here.trace {
            elsewhere += 1;
            println!("-- {name} at {:?} on mJS, and at {:?} here\n{source}", there.trace, here.trace);
        } else if there != here {
            different += 1;
            println!("-- {name}\n{source}-- mJS\n{there}-- ours\n{here}");
        } else if there.trace.is_empty() {
            whole += 1;
        } else {
            stopped += 1;
        }
    }
    println!(
        "{whole} the same to the end, {stopped} up to the same error, {elsewhere} up to the same error in another line, \
         {different} different"
    );
    if different == 0 { ExitCode::SUCCESS } else { ExitCode::FAILURE }
}
