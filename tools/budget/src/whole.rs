// SPDX-License-Identifier: GPL-3.0-only

//! The finished firmware, which must not get larger by surprise. What it took last is in a file of the repository, and a
//! change that has to make it larger writes the file again, so that whoever reads the change sees by how much.

use std::collections::BTreeMap;
use std::error::Error;
use std::fs;
use std::path::Path;
use std::process::ExitCode;

use oxiflipper_pack::number;

use crate::oversized::{Host, Oversized, Which};
use crate::table;

/// The bytes of each region, by its name.
type Kept = BTreeMap<String, u64>;

pub fn look(has_hosts: bool, since: Option<&Path>, keep: Option<&Path>) -> Result<ExitCode, Box<dyn Error>> {
    let whole = Oversized::build(Which::Whole(&Host::ALL))?;
    println!("{}", table::oversized(&whole));
    if has_hosts {
        let [apps, scripts] = Host::ALL;
        let others: [(&str, &[Host]); 3] =
            [("Without apps", &[scripts]), ("Without scripts", &[apps]), ("Without both", &[])];
        let mut all = vec![("With both", whole.regions.clone())];
        for (name, hosts) in others {
            all.push((name, Oversized::build(Which::Whole(hosts))?.regions));
        }
        println!("\n{}", table::hosts(&all));
    }

    let mut now: Kept = whole.regions.iter().map(|region| (region.name.to_owned(), region.takes)).collect();
    // The guard starts at a whole kilobyte, so what is less than that shows only here.
    now.insert("Memory, only what is always there".to_owned(), whole.always_there);
    let mut is_larger = false;
    if let Some(file) = since {
        let before: Kept = serde_json::from_slice(&fs::read(file)?)?;
        println!("\n### Since it was written down\n");
        for (name, takes) in &now {
            let old = before.get(name).copied().unwrap_or(0);
            is_larger |= *takes > old;
            let (change, most) = (takes.abs_diff(old), number(old));
            let line = match takes.cmp(&old) {
                std::cmp::Ordering::Equal => format!("as before, {most}"),
                std::cmp::Ordering::Less => format!("{} less than {most}", number(change)),
                std::cmp::Ordering::Greater => format!("**{} more** than {most}", number(change)),
            };
            println!("- {name}: {line}");
        }
        if is_larger {
            println!(
                "\nThe finished firmware got larger. If that has to be, `cargo budget --whole --keep {}` writes it down, \
                 and the pull request says why.",
                file.display()
            );
        }
    }
    if let Some(file) = keep {
        fs::write(file, serde_json::to_string_pretty(&now)? + "\n")?;
    }
    Ok(if is_larger { ExitCode::FAILURE } else { ExitCode::SUCCESS })
}
