// SPDX-License-Identifier: GPL-3.0-only

//! Says what the firmware and its parts take on the chip, and which crates that comes from. It fails when one is too
//! large.
//!
//! ```sh
//! cargo budget                 # the firmware, and each part that comes from the card
//! cargo budget badusb          # the crates that one part is made of
//! cargo budget --stack         # the deepest ways through the firmware, function by function
//! cargo budget --stack FILE    # the same for a program that is built: an example, or a part in target/modules/at-0
//! cargo budget --keep FILE     # also writes the numbers down
//! cargo budget --since FILE    # also says what changed since they were written, maybe in another checkout
//! cargo budget --oversized     # the firmware alone, also when it does not fit: by how much, and what is large in it
//! cargo budget --oversized --features begun    # the same with other features of the firmware
//! cargo budget --whole         # the finished firmware, as far as it can be linked: `firmware/examples/whole.rs`
//! cargo budget --whole --hosts # also without what runs apps, without what runs scripts, and without both
//! cargo budget --whole --since firmware/whole.json    # fails when it is larger than what was written down there
//! cargo budget --whole --keep firmware/whole.json     # writes it down, for a change that has to make it larger
//! cargo budget --arena         # what of the finished firmware is in the arena at the same moment, and whether it fits
//! cargo budget --arena nfc-scan    # the same for one part, app or script, block by block
//! ```
//!
//! It only reads programs that are really linked. So a crate counts from when something uses it, and no list has to
//! name it.

mod arena;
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

/// Flash for the firmware: from behind the part that starts it to before what it keeps, as in `firmware/memory.x`.
const FLASH: u64 = (Page::THEME.start - Page::FIRMWARE) as u64 * PAGE as u64;
/// What has to be left for the stack, whatever the way through the calls says, which knows nothing of the calls through a
/// pointer. The emulator saw it 11.4 KB deep so far. An example has to leave as much: `firmware/build.rs`.
const STACK: u64 = 14 * 1024;

const QUOTES: &str = "The firmware can write a text between quotes, which takes nearly 5 KB of tables. `{:?}` of a text or \
                      of a letter does it, and so does the panic of `text[from..to]`. `text.get(from..to)` has none.";

const USAGE: &str = "usage: cargo budget [PART | --stack [PROGRAM]] [--since FILE] [--keep FILE]
       cargo budget --oversized [--features NAMES]
       cargo budget --whole [--hosts] [--since FILE] [--keep FILE]
       cargo budget --arena [PART | APP]";

/// How many places in its source a program may have in it. There is none now. A few would be of code that looks at them
/// itself, and as soon as a panic does there are hundreds.
const PLACES: u64 = 16;

fn main() -> Result<ExitCode, Box<dyn Error>> {
    let (mut part, mut since, mut keep, mut shows_stack) = (None, None, None, false);
    let (mut is_oversized, mut is_whole, mut has_hosts, mut features) = (false, false, false, None);
    let mut is_arena = false;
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
            "--arena" => {
                is_arena = true;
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

    if is_arena {
        return arena::look(part.as_deref());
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
        found.push(QUOTES.to_owned());
    }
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
        ("stack of the card", image.card.0.bytes, image.card.1),
        ("stack of the errands", image.errands.0.bytes, image.errands.1),
        ("memory from the start", image.memory, always),
    ]
    .map(|(what, takes, most)| (format!("The {what} of the firmware"), takes, most));
    let parts = now
        .parts
        .iter()
        .map(|(name, part)| (format!("The part `{name}`"), part.memory, parts::kind_of(name).most(image.arena)));
    let too_many = [("The firmware".to_owned(), &image.places)]
        .into_iter()
        .chain(now.parts.iter().map(|(name, part)| (format!("The part `{name}`"), &part.places)))
        .filter(|(_, places)| places.len() as u64 > PLACES)
        .map(|(what, places)| {
            let first = places.iter().take(3).map(|place| format!("`{place}`")).collect::<Vec<_>>().join(", ");
            let why = "As soon as something reads where a panic was, such as `PanicInfo` or the caller of a function with \
                       `#[track_caller]`, every panic brings its place along, which takes tens of kilobytes. \
                       `cargo crash` finds it without them.";
            format!("{what} has {} places of its source in it, such as {first}. {why}", places.len())
        });
    let own = [("the firmware".to_owned(), image.own)].into_iter();
    let own = own.chain(now.parts.iter().map(|(name, part)| (format!("the part `{name}`"), part.own)));
    let own = own.filter_map(|(of, own)| own.map(|(takes, most)| (format!("A stack in {of}"), takes.bytes, most)));
    let too_large = firmware.into_iter().chain(parts).chain(own).filter(|(_, takes, most)| takes > most);
    too_large
        .map(|(what, takes, most)| {
            let [takes, most, over] = [takes, most, takes - most].map(number);
            format!("{what} takes {takes} bytes. That is {over} more than the {most} that it may take.")
        })
        .chain(too_many)
        .collect()
}
