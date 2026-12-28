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
//! cargo budget --oversized     # the firmware alone, also when it does not fit: by how much, and what is large in it
//! cargo budget --oversized --features begun    # the same with other features of the firmware
//! cargo budget --whole         # the finished firmware, as far as it can be linked: `firmware/examples/whole.rs`
//! cargo budget --whole --hosts # also without what runs apps, without what runs scripts, and without both
//! cargo budget --whole --since firmware/whole.json    # fails when it is larger than what was written down there
//! cargo budget --whole --keep firmware/whole.json     # writes it down, for a change that has to make it larger
//! ```
//!
//! It only reads programs that are really linked. So a crate counts from when something uses it, and no list has to
//! name it.

mod measure;
mod oversized;
mod parts;
mod table;
mod whole;

use std::env;
use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use measure::{Measure, Programs, Ways};
use oversized::{Oversized, Which};
use oxiflipper_pack::number;
use oxiflipper_rescue::{PAGE, Page};

/// What happens when the firmware is larger than its limits.
const FIRMWARE: Gate = Gate::Fails;

/// Flash for the firmware: from behind the part that starts it to before what it keeps, as in `firmware/memory.x`.
const FLASH: u64 = (Page::THEME.start - Page::FIRMWARE) as u64 * PAGE as u64;
/// What has to be left for the stack, whatever the way through the calls says, which knows nothing of the calls through a
/// pointer. The emulator saw it 11.4 KB deep so far.
const STACK: u64 = 14 * 1024;

const QUOTES: &str = "The firmware can write a text between quotes, which takes nearly 5 KB of tables. `{:?}` of a text or \
                      of a letter does it, and so does the panic of `text[from..to]`. `text.get(from..to)` has none.";

const USAGE: &str = "usage: cargo budget [PART | --stack [PROGRAM]] [--since FILE] [--keep FILE]
       cargo budget --oversized [--features NAMES]
       cargo budget --whole [--hosts] [--since FILE] [--keep FILE]";
/// How many places in its source a program may have in it. There is none now. A few would be of code that looks at them
/// itself, and as soon as a panic does there are hundreds.
const PLACES: u64 = 16;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Gate {
    Warns,
    Fails,
}

fn main() -> Result<ExitCode, Box<dyn Error>> {
    let (mut part, mut since, mut keep, mut shows_stack) = (None, None, None, false);
    let (mut is_oversized, mut is_whole, mut has_hosts, mut features) = (false, false, false, None);
    let mut arguments = env::args().skip(1);
    while let Some(argument) = arguments.next() {
        let file = match &*argument {
            "--since" => &mut since,
            "--keep" => &mut keep,
            "--stack" => {
                shows_stack = true;
                continue;
            }
            "--oversized" => {
                is_oversized = true;
                continue;
            }
            "--whole" => {
                is_whole = true;
                continue;
            }
            "--hosts" => {
                has_hosts = true;
                continue;
            }
            "--features" => {
                features = Some(arguments.next().ok_or("--features needs their names")?);
                continue;
            }
            name if !name.starts_with('-') && part.is_none() => {
                part = Some(argument);
                continue;
            }
            _ => return Err(USAGE.into()),
        };
        *file = Some(PathBuf::from(arguments.next().ok_or_else(|| format!("{argument} needs a file"))?));
    }

    if is_whole {
        return whole::look(has_hosts, since.as_deref(), keep.as_deref());
    }
    if is_oversized {
        let firmware = Oversized::build(Which::Firmware(features.as_deref()))?;
        println!("{}", table::oversized(&firmware));
        return Ok(if firmware.is_over() { ExitCode::FAILURE } else { ExitCode::SUCCESS });
    }
    if features.is_some() || has_hosts {
        return Err(USAGE.into());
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

    let mut found = too_large(&now);
    if now.image.quotes {
        found.push((FIRMWARE, QUOTES.to_owned()));
    }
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
    let always = (image.memory + image.room).saturating_sub(STACK);
    let firmware = [
        ("flash", image.flash, FLASH),
        ("stack", image.stack.all().bytes, image.room),
        ("memory from the start", image.memory, always),
    ]
    .map(|(what, takes, most)| (FIRMWARE, format!("The {what} of the firmware"), takes, most));
    let parts = now.parts.iter().map(|(name, part)| {
        let gate = if parts::is_to_be_cut(name) { Gate::Warns } else { Gate::Fails };
        (gate, format!("The part `{name}`"), part.memory, parts::kind_of(name).most(image.arena))
    });
    let too_many = [("The firmware".to_owned(), &image.places)]
        .into_iter()
        .chain(now.parts.iter().map(|(name, part)| (format!("The part `{name}`"), &part.places)))
        .filter(|(_, places)| places.len() as u64 > PLACES)
        .map(|(what, places)| {
            let first = places.iter().take(3).map(|place| format!("`{place}`")).collect::<Vec<_>>().join(", ");
            let why = "As soon as something reads where a panic was, such as `PanicInfo` or the caller of a function with \
                       `#[track_caller]`, every panic brings its place along, which takes tens of kilobytes. \
                       `cargo crash` finds it without them.";
            (Gate::Fails, format!("{what} has {} places of its source in it, such as {first}. {why}", places.len()))
        });
    let too_large = firmware.into_iter().chain(parts).filter(|(_, _, takes, most)| takes > most);
    too_large
        .map(|(gate, what, takes, most)| {
            let [takes, most, over] = [takes, most, takes - most].map(number);
            (gate, format!("{what} takes {takes} bytes. That is {over} more than the {most} that it may take."))
        })
        .chain(too_many)
        .collect()
}
