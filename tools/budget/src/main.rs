// SPDX-License-Identifier: GPL-3.0-only

//! Says what the firmware and its parts take on the chip, and which crates that comes from. It fails when one is too
//! large.
//!
//! ```sh
//! cargo budget                 # the firmware, and each part that comes from the card
//! cargo budget badusb          # the crates that one part is made of
//! cargo budget --keep FILE     # also writes the numbers down
//! cargo budget --since FILE    # also says what changed since they were written, maybe in another checkout
//! ```
//!
//! It only reads the programs that are really linked. So a crate counts from when something uses it, and no list has to
//! name it.

mod measure;
mod parts;
mod program;
mod stack;
mod table;

use std::env;
use std::error::Error;
use std::fs;
use std::path::PathBuf;
use std::process::ExitCode;

use measure::{Measure, Programs};
use oxiflipper_rescue::{PAGE, Page};
use table::number;

/// What happens when the firmware is larger than its limits. The first one that has the skeleton of the platform in it is
/// not linked yet, and after that this is `Gate::Fails`. Until then the stack is over its limit on paper: the start of
/// `main` counts below the deepest task, and it ends before any task runs.
const FIRMWARE: Gate = Gate::Warns;

/// Flash for the firmware: from behind the part that starts it to before what it keeps, as in `firmware/memory.x`.
const FLASH: u64 = (Page::THEME.start - Page::FIRMWARE) as u64 * PAGE as u64;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Gate {
    Warns,
    Fails,
}

fn main() -> Result<ExitCode, Box<dyn Error>> {
    let (mut part, mut since, mut keep) = (None, None, None);
    let mut arguments = env::args().skip(1);
    while let Some(argument) = arguments.next() {
        let file = match &*argument {
            "--since" => &mut since,
            "--keep" => &mut keep,
            name if !name.starts_with('-') && part.is_none() => {
                part = Some(argument);
                continue;
            }
            _ => return Err("usage: cargo budget [PART] [--since FILE] [--keep FILE]".into()),
        };
        *file = Some(PathBuf::from(arguments.next().ok_or_else(|| format!("{argument} needs a file"))?));
    }

    let programs = Programs::build()?;
    if let Some(name) = part {
        println!("{}", table::crates(&programs.crates_of(&name)?, None));
        return Ok(ExitCode::SUCCESS);
    }
    let now = Measure::of(&programs)?;
    // One that is not there, or that another version of this wrote, is nothing to compare with.
    let before: Option<Measure> =
        since.as_ref().and_then(|file| fs::read(file).ok()).and_then(|bytes| serde_json::from_slice(&bytes).ok());
    println!("{}", table::write(&now, before.as_ref()));
    if since.is_some() && before.is_none() {
        println!("\nThere are no older numbers to compare with.");
    }
    if let Some(file) = keep {
        if let Some(folder) = file.parent() {
            fs::create_dir_all(folder)?;
        }
        fs::write(file, serde_json::to_vec(&now)?)?;
    }

    let found = too_large(&now);
    for (gate, title) in [(Gate::Fails, "Too large"), (Gate::Warns, "Too large, and only a warning for now")] {
        let lines: Vec<_> = found.iter().filter(|(one, _)| *one == gate).collect();
        if !lines.is_empty() {
            println!("\n### {title}\n");
        }
        for (_, line) in lines {
            println!("- {line}");
        }
    }
    let has_failed = found.iter().any(|(gate, _)| *gate == Gate::Fails);
    Ok(if has_failed { ExitCode::FAILURE } else { ExitCode::SUCCESS })
}

fn too_large(now: &Measure) -> Vec<(Gate, String)> {
    let image = &now.image;
    let firmware = [("flash", image.flash, FLASH), ("stack", image.stack.all().bytes, image.room)]
        .map(|(what, takes, most)| (FIRMWARE, format!("The {what} of the firmware"), takes, most));
    let parts = now
        .parts
        .iter()
        .map(|(name, part)| (Gate::Fails, format!("The part `{name}`"), part.memory, parts::kind_of(name).most()));
    let too_large = firmware.into_iter().chain(parts).filter(|(_, _, takes, most)| takes > most);
    too_large
        .map(|(gate, what, takes, most)| {
            let [takes, most, over] = [takes, most, takes - most].map(number);
            (gate, format!("{what} takes {takes} bytes. That is {over} more than the {most} that it may take."))
        })
        .collect()
}
