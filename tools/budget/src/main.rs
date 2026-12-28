// SPDX-License-Identifier: GPL-3.0-only

//! Says what the firmware and its parts take on the chip, and which crates that comes from. It fails when one is too
//! large.
//!
//! ```sh
//! cargo budget                 # the firmware, and each part that comes from the card
//! cargo budget badusb          # the crates that one part is made of
//! cargo budget --stack         # the deepest ways through the firmware, function by function
//! cargo budget --stack FILE    # the same for a program that is built: an example, or a firmware with other features
//! cargo budget --keep FILE     # also writes the numbers down
//! cargo budget --since FILE    # also says what changed since they were written, maybe in another checkout
//! ```
//!
//! It only reads the programs that are really linked. So a crate counts from when something uses it, and no list has to
//! name it.

mod measure;
mod parts;
mod table;

use std::env;
use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use measure::{Measure, Programs, Ways};
use oxiflipper_pack::number;
use oxiflipper_rescue::{PAGE, Page};

/// Flash for the firmware: from behind the part that starts it to before what it keeps, as in `firmware/memory.x`.
const FLASH: u64 = (Page::THEME.start - Page::FIRMWARE) as u64 * PAGE as u64;
/// What has to be left for the stack, whatever the way through the calls says, which knows nothing of the calls through a
/// pointer. The emulator saw it 11.4 KB deep so far.
const STACK: u64 = 14 * 1024;

fn main() -> Result<ExitCode, Box<dyn Error>> {
    let (mut part, mut since, mut keep, mut shows_stack) = (None, None, None, false);
    let mut arguments = env::args().skip(1);
    while let Some(argument) = arguments.next() {
        let file = match &*argument {
            "--since" => &mut since,
            "--keep" => &mut keep,
            "--stack" => {
                shows_stack = true;
                continue;
            }
            name if !name.starts_with('-') && part.is_none() => {
                part = Some(argument);
                continue;
            }
            _ => return Err("usage: cargo budget [PART | --stack [PROGRAM]] [--since FILE] [--keep FILE]".into()),
        };
        *file = Some(PathBuf::from(arguments.next().ok_or_else(|| format!("{argument} needs a file"))?));
    }

    if shows_stack {
        println!("{}", table::ways(&Ways::of(part.as_ref().map(Path::new))?));
        return Ok(ExitCode::SUCCESS);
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
    if found.is_empty() {
        return Ok(ExitCode::SUCCESS);
    }
    println!("\n### Too large\n");
    for line in found {
        println!("- {line}");
    }
    Ok(ExitCode::FAILURE)
}

fn too_large(now: &Measure) -> Vec<String> {
    let image = &now.image;
    let always = (image.memory + image.room).saturating_sub(STACK);
    let firmware = [
        ("flash", image.flash, FLASH),
        ("stack", image.stack.all().bytes, image.room),
        ("memory from the start", image.memory, always),
    ]
    .map(|(what, takes, most)| (format!("The {what} of the firmware"), takes, most));
    let parts = now
        .parts
        .iter()
        .map(|(name, part)| (format!("The part `{name}`"), part.memory, parts::kind_of(name).most(image.arena)));
    let too_large = firmware.into_iter().chain(parts).filter(|(_, takes, most)| takes > most);
    too_large
        .map(|(what, takes, most)| {
            let [takes, most, over] = [takes, most, takes - most].map(number);
            format!("{what} takes {takes} bytes. That is {over} more than the {most} that it may take.")
        })
        .collect()
}
