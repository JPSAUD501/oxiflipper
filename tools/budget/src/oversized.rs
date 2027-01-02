// SPDX-License-Identifier: GPL-3.0-only

//! The firmware when it does not fit. The linker stops there and says little, so this links it with room for anything, at
//! addresses that the chip does not have, and says what is too much and what is large. It is for counting: nothing can run
//! or ship this program.
//!
//! It can be the firmware as it is today, or the whole one of `firmware/examples/whole.rs`, with all that is still to be
//! joined to it.

use std::cmp::Reverse;
use std::env;
use std::error::Error;
use std::fs;
use std::path::PathBuf;

use oxiflipper_modules::guard;
use oxiflipper_pack::{Parts, Pieces, TARGET, Workspace, built::Program, run};

use crate::STACK;
use crate::measure::{Crates, owner};

/// How many of the largest things are shown.
const LARGEST: usize = 40;
/// The same for the memory, which has far fewer.
const LARGEST_IN_MEMORY: usize = 15;

pub struct Oversized {
    pub regions: Vec<Region>,
    /// The first memory without its guard and the stack.
    pub always_there: u64,
    /// What each crate has in the flash under a name of its own.
    pub crates: Crates,
    /// Constants without a name, such as texts and tables of a `match`. Nobody can say whose they are.
    pub nameless: u64,
    /// What is on the card and not here, as a table.
    pub pieces: String,
    pub largest: Vec<Thing>,
    pub largest_in_memory: Vec<Thing>,
}

/// A piece of the memory of the chip, with a size that a program cannot change.
#[derive(Clone)]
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

/// What is linked.
#[derive(Clone, Copy)]
pub enum Which<'f> {
    /// The firmware, with these features of it.
    Firmware(Option<&'f str>),
    /// `firmware/examples/whole.rs`, with these hosts.
    Whole(&'f [Host]),
}

/// What runs programs that are no part of the firmware. Each is a feature of it by this name.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Host {
    Apps,
    Scripts,
}

impl Host {
    pub const ALL: [Self; 2] = [Self::Apps, Self::Scripts];

    pub const fn name(self) -> &'static str {
        match self {
            Self::Apps => "apps",
            Self::Scripts => "scripts",
        }
    }
}

/// A program that is linked with room for anything.
pub struct Linked {
    pub workspace: Workspace,
    path: PathBuf,
    pub bytes: Vec<u8>,
    /// What it loads from the card, when it knows that.
    pub parts: Option<Parts>,
}

impl Linked {
    pub fn build(which: Which<'_>) -> Result<Self, Box<dyn Error>> {
        let workspace = Workspace::find()?;
        // Not where the real one goes. What is built on the way is the same as for that.
        let target = workspace.root.join("target/oversized");
        let mut cargo = workspace.firmware();
        cargo.env("OXIFLIPPER_OVERSIZED", "1").env("CARGO_BUILD_BUILD_DIR", workspace.root.join("target"));
        // The number has to be the same for the same source, whenever it is built.
        cargo.env("SOURCE_DATE_EPOCH", "0");
        cargo.arg("--target-dir").arg(&target);
        let mut parts = None;
        let name = match which {
            Which::Firmware(features) => {
                if let Some(features) = features {
                    cargo.args(["--features", features]);
                }
                "oxiflipper"
            }
            Which::Whole(hosts) => {
                // A firmware that knows no part never loads one, and then the linker leaves out all that does.
                parts = Some(workspace.parts()?);
                cargo.env("OXIFLIPPER_MODULES", workspace.parts_folder());
                let hosts = hosts.iter().map(|host| host.name());
                let features: Vec<_> = core::iter::once("begun").chain(hosts).collect();
                cargo.args(["--example", "whole", "--features", &features.join(",")]);
                "examples/whole"
            }
        };
        run(&mut cargo)?;
        let path = target.join(TARGET).join("release").join(name);
        let bytes = fs::read(&path)?;
        Ok(Self { workspace, path, bytes, parts })
    }
}

impl Oversized {
    pub fn build(which: Which<'_>) -> Result<Self, Box<dyn Error>> {
        let Linked { workspace, path, bytes, .. } = Linked::build(which)?;
        let limits = Limits(fs::read_to_string(workspace.root.join("firmware/memory.x"))?);
        let mut program = Program::read(&bytes, &workspace.root)?;
        program.flash -= home_of_others(&bytes)?;
        Self::of(&program, &limits, Pieces::of(&path).table())
    }

    fn of(program: &Program, limits: &Limits, pieces: String) -> Result<Self, Box<dyn Error>> {
        let size_of = |names: &[&str]| {
            let sections = program.sections.iter().filter(|section| names.contains(&&*section.name));
            sections.map(|section| section.size).sum::<u64>()
        };
        // The stack of the card is before the rest, in a firmware that has one.
        let first = program.sections.iter().filter(|section| [".card_stack", ".data"].contains(&&*section.name));
        let start = first.map(|section| section.address).min().ok_or("there is no .data")?;
        let end = program.free.as_ref().ok_or("the firmware does not say where its stack is")?.start;
        let always_there = end - start;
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
            always_there,
            crates,
            nameless,
            pieces,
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

/// What the flash has of the folder where Cargo keeps the crates of others. Each panic in one of them names its file from
/// there, and the folder has a longer name on one computer than on another.
fn home_of_others(program: &[u8]) -> Result<u64, Box<dyn Error>> {
    let own = env::var_os("CARGO_HOME").map(PathBuf::from);
    let home = own.or_else(|| Some(env::home_dir()?.join(".cargo"))).ok_or("nobody has a home here")?;
    let home = home.into_os_string().into_encoded_bytes();
    Ok((Program::count(program, &home)? * home.len()) as u64)
}
