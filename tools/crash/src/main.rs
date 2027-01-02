// SPDX-License-Identifier: GPL-3.0-only

//! Says where in the source a crash was. The device only keeps addresses, because the names of its files and functions
//! would not fit in its flash.
//!
//! ```sh
//! cargo crash PROGRAMS REPORT.txt                  # the report that the device left on the card
//! cargo crash PROGRAMS 0001a2c4 infrared-saving    # the code that it shows, or the callers from its log
//! cargo crash PROGRAMS 0001a2c4 theme.piece        # the same in a piece of the firmware
//! ```
//!
//! PROGRAMS is the folder that `cargo bundle` left beside the package that is on the device. A program from `target` will do
//! too, such as that of `cargo firmware`, of an example or of an app. Then the parts are those of the last build there.

mod program;
mod report;

use std::{
    env,
    error::Error,
    fs,
    path::{Path, PathBuf},
    process::ExitCode,
};

use oxiflipper_pack::{Origin, PIECE, Pieces, Workspace};
use program::Program;
use report::Report;

/// Where the flash starts. What is below it is counted from the start of a part, of a piece or of an app.
const FLASH: u32 = 0x0800_0000;

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            eprintln!("{why}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), Box<dyn Error>> {
    let arguments: Vec<_> = env::args().skip(1).collect();
    let [programs, asked @ ..] = &arguments[..] else {
        return Err("usage: cargo crash PROGRAMS (REPORT | CODE...)".into());
    };
    let report = match asked {
        [] => return Err("It takes a report, or the code that the device shows.".into()),
        [file] if Path::new(file).is_file() => Report::read(&fs::read_to_string(file)?),
        words => Report::of_words(words)?,
    };

    let workspace = Workspace::find()?;
    let programs = PathBuf::from(programs);
    let (path, origin) = match programs.is_dir() {
        true => (programs.join("firmware"), Origin::kept(&programs)?),
        false => (programs, workspace.last_parts()?),
    };
    let firmware = Program::read(&path)?;
    check(&report, &firmware, &path)?;
    if !report.said.is_empty() {
        println!("{}\n", report.said);
    }
    if report.places().next().is_none() {
        return Err("There is no address in this report.".into());
    }

    let is_of_part = report.places().any(|place| place < FLASH);
    let part = match &report.part {
        Some(name) if is_of_part => {
            let found = if name.ends_with(PIECE) {
                Pieces::of(&path).described(&workspace, name, firmware.bytes())
            } else {
                origin.described(&workspace, name, firmware.bytes())
            };
            Some(Program::read(&found?)?)
        }
        _ => None,
    };
    let has = |place: &u32| part.is_some() && *place < FLASH;
    let (in_part, in_firmware): (Vec<_>, Vec<_>) = report.places().partition(has);
    let mut found = firmware.lines(&in_firmware, &workspace.root)?;
    if let Some(part) = &part {
        found.extend(part.lines(&in_part, &workspace.root)?);
    }
    for place in report.places() {
        let name = report.part.as_deref().filter(|_| has(&place)).unwrap_or_default();
        println!("{place:08x} {name}");
        found[&place].iter().for_each(|line| println!("    {line}"));
    }
    Ok(())
}

/// An address of another build leads to some other line, and nothing about that looks wrong.
fn check(report: &Report, program: &Program, path: &Path) -> Result<(), Box<dyn Error>> {
    let path = path.display();
    match (&report.build, program.build()?) {
        (Some(crashed), Some(here)) if *crashed != here => {
            let why = format!("The crash was in build {crashed}, and {path} is build {here}.");
            Err(format!("{why} It takes the program that was on the device.").into())
        }
        (None, Some(here)) => {
            println!(
                "{path} is build {here}. The device shows its own beside its version, and it has to be the same.\n"
            );
            Ok(())
        }
        _ => Ok(()),
    }
}
