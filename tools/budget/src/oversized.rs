// SPDX-License-Identifier: GPL-3.0-only

//! The firmware when it does not fit. The linker stops there and says little, so this links it with room for anything, at
//! addresses that the chip does not have, and says what is too much and what is large. It is for counting: nothing can run
//! or ship this program.

use std::cmp::Reverse;
use std::error::Error;
use std::fs;

use oxiflipper_pack::{Workspace, built::Program, run};
use oxiflipper_services::record::guard;

use crate::STACK;
use crate::measure::{Crates, Programs, owner};

/// How many of the largest things are shown.
const LARGEST: usize = 30;
/// The same for the memory, which has far fewer.
const LARGEST_IN_MEMORY: usize = 15;

pub struct Oversized {
    pub regions: Vec<Region>,
    /// What each crate has in the flash under a name of its own.
    pub crates: Crates,
    /// Constants without a name, such as texts and tables of a `match`. Nobody can say whose they are.
    pub nameless: u64,
    pub largest: Vec<Thing>,
    pub largest_in_memory: Vec<Thing>,
}

/// A piece of the memory of the chip, with a size that a program cannot change.
pub struct Region {
    pub name: &'static str,
    pub takes: u64,
    pub most: u64,
}

pub struct Thing {
    pub name: String,
    pub owner: String,
    pub bytes: u64,
}

impl Oversized {
    /// With the features of the firmware that `features` names, as Cargo takes them.
    pub fn build(features: Option<&str>) -> Result<Self, Box<dyn Error>> {
        let workspace = Workspace::find()?;
        // Not where the real one goes. What is built on the way is the same as for that.
        let target = workspace.root.join("target/oversized");
        let mut cargo = workspace.build("oxiflipper-firmware");
        cargo.env("OXIFLIPPER_OVERSIZED", "1").env("CARGO_BUILD_BUILD_DIR", workspace.root.join("target"));
        cargo.arg("--target-dir").arg(&target);
        if let Some(features) = features {
            cargo.args(["--features", features]);
        }
        run(&mut cargo)?;
        let limits = Limits(fs::read_to_string(workspace.root.join("firmware/memory.x"))?);
        Self::of(&Programs::firmware_in(&target, &workspace.root)?, &limits)
    }

    fn of(program: &Program, limits: &Limits) -> Result<Self, Box<dyn Error>> {
        let size_of = |names: &[&str]| {
            let sections = program.sections.iter().filter(|section| names.contains(&&*section.name));
            sections.map(|section| section.size).sum::<u64>()
        };
        // The stack of the card is before the rest, in a firmware that has one.
        let first = program.sections.iter().filter(|section| [".card_stack", ".data"].contains(&&*section.name));
        let start = first.map(|section| section.address).min().ok_or("there is no .data")?;
        let end = program.free.as_ref().ok_or("the firmware does not say where its stack is")?.start;
        let memory = u64::from(guard(end.try_into()?).end) - start + STACK;
        let regions = vec![
            Region { name: "Flash", takes: program.flash, most: limits.of("FLASH")? },
            Region { name: "Memory, with its guard and 14 KB of stack", takes: memory, most: limits.of("RAM")? },
            Region {
                name: "Beside the second core",
                takes: size_of(&[".shared", ".beside"]),
                most: limits.of("SHARED")?,
            },
            Region { name: "The second half of that", takes: size_of(&[".beyond"]), most: limits.of("BEYOND")? },
        ];

        let is_in_flash = |address| {
            let mut sections = program.sections.iter().filter(|section| section.is_in_flash);
            sections.any(|section| (section.address..section.address + section.size).contains(&address))
        };
        let functions = program.functions.iter().map(|one| (one.address, one.size, &one.name, &one.file));
        let values = program.values.iter().map(|one| (one.address, one.size, &one.name, &one.file));
        let things = functions.chain(values).map(|(address, bytes, name, file)| {
            (is_in_flash(address), Thing { name: name.clone(), owner: owner(file.as_deref()), bytes })
        });
        let (flash, others): (Vec<_>, Vec<_>) = things.partition(|(is_in_flash, _)| *is_in_flash);
        let mut crates = Crates::new();
        for (_, thing) in &flash {
            *crates.entry(thing.owner.clone()).or_default() += thing.bytes;
        }
        let nameless = program.flash.saturating_sub(crates.values().sum());
        Ok(Self {
            regions,
            crates,
            nameless,
            largest: largest(flash, LARGEST),
            largest_in_memory: largest(others, LARGEST_IN_MEMORY),
        })
    }

    pub fn is_over(&self) -> bool {
        self.regions.iter().any(|region| region.takes > region.most)
    }
}

fn largest(things: Vec<(bool, Thing)>, count: usize) -> Vec<Thing> {
    let mut things: Vec<_> = things.into_iter().map(|(_, thing)| thing).collect();
    things.sort_by_key(|thing| Reverse(thing.bytes));
    things.truncate(count);
    things
}

/// The text of `firmware/memory.x`, which has the sizes of the chip.
struct Limits(String);

impl Limits {
    fn of(&self, region: &str) -> Result<u64, Box<dyn Error>> {
        let mut lines = self.0.lines().filter(|line| line.split_whitespace().next() == Some(region));
        let length = lines.find_map(|line| line.split_once("LENGTH = ")?.1.trim().strip_suffix('K')?.parse().ok());
        Ok(length.map(|kilobytes: u64| kilobytes * 1024).ok_or_else(|| format!("memory.x has no size of {region}"))?)
    }
}
