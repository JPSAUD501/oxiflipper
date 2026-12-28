// SPDX-License-Identifier: GPL-3.0-only

//! Makes the package of each app, for the folder `apps` of the SD card, and says what each takes. It fails when one is too
//! large.
//!
//! ```sh
//! cargo apps                        # only the packages
//! cargo apps counter tetris         # only these
//! cargo apps --example app_test     # also this example of the firmware, with the packages in it that it opens. What comes
//!                                   # after its name is for `cargo build`
//! ```
//!
//! They are in `target/apps`, each beside the notice that has to go with it.

use std::env;
use std::error::Error;
use std::process::ExitCode;

use oxiflipper_pack::packages::Package;
use oxiflipper_pack::{Workspace, number, run};

/// All that an app has in memory while it is open: its code, its constants, what it keeps, its room, its stack and its desk.
/// Not all of what is free is for an app, because a module of the firmware may have to be beside it.
const MOST: u32 = 112 * 1_024;

/// Those that take more, and how much they may take until they do not any more. No app is ever added here, and no number
/// grows.
const LARGER: [(&str, u32); 7] = [
    ("chess", 122_880),
    ("flip_crypt", 124_928),
    ("flipbip", 122_880),
    ("flizzer_tracker", 139_264),
    ("iconedit", 139_264),
    ("pinball0", 118_784),
    ("totp", 139_264),
];

fn main() -> Result<ExitCode, Box<dyn Error>> {
    let workspace = Workspace::find()?;
    let mut only: Vec<String> = env::args().skip(1).collect();
    let more = only.split_off(only.iter().position(|word| word.starts_with('-')).unwrap_or(only.len()));
    let packages = workspace.packages(&only)?;
    println!("{}", table(&packages));

    if let [first, rest @ ..] = &more[..] {
        let example = rest.first().filter(|_| first == "--example").ok_or("say --example and its name first")?;
        let trial = workspace.trial(example)?;
        run(workspace.build("oxiflipper-firmware").env("OXIFLIPPER_APPS", trial).args(more))?;
    }

    let wrong = wrong(&packages);
    if wrong.is_empty() {
        return Ok(ExitCode::SUCCESS);
    }
    println!("\n### Too large\n");
    wrong.iter().for_each(|line| println!("- {line}"));
    Ok(ExitCode::FAILURE)
}

fn most_of(id: &str) -> u32 {
    LARGER.iter().find(|(larger, _)| *larger == id).map_or(MOST, |(_, most)| *most)
}

/// The largest first.
fn table(packages: &[Package]) -> String {
    let mut packages: Vec<_> = packages.iter().collect();
    packages.sort_by_key(|package| (u32::MAX - package.memory, &package.id));
    let head = ["App", "Code", "Constants", "State", "Room", "Stack", "Memory", "Limit", "File"];
    let mut lines = vec![row(&head.map(str::to_owned)), format!("|{}", " --- |".repeat(head.len()))];
    for package in &packages {
        let Package { id, code, constants, state, room, stack, memory, file, has_notice: _ } = package;
        let numbers = [code, constants, state, room, stack, memory, &most_of(id), file];
        lines.push(row(&[&[id.clone()][..], &numbers.map(|bytes| number((*bytes).into()))].concat()));
    }
    let file: u64 = packages.iter().map(|package| u64::from(package.file)).sum();
    lines.push(format!("\n{} packages, which take {} bytes of the card.", packages.len(), number(file)));
    lines.join("\n")
}

fn row(cells: &[String]) -> String {
    format!("| {} |", cells.join(" | "))
}

fn wrong(packages: &[Package]) -> Vec<String> {
    let mut wrong = Vec::new();
    for Package { id, memory, .. } in packages {
        let most = most_of(id);
        if *memory > most {
            let [memory, over, most] = [*memory, memory - most, most].map(|bytes| number(bytes.into()));
            wrong.push(format!(
                "`{id}` takes {memory} bytes of memory. That is {over} more than the {most} that it may take."
            ));
        } else if most > MOST && *memory <= MOST {
            wrong.push(format!("`{id}` is as small as the others now, so it has to leave `LARGER`."));
        }
    }
    wrong
}
