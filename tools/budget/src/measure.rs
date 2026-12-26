// SPDX-License-Identifier: GPL-3.0-only

//! What the firmware and its parts take, read from the programs that are linked.

use std::cmp::Reverse;
use std::collections::BTreeMap;
use std::env;
use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use oxiflipper_pack::{TARGET, Workspace, run};
use oxiflipper_services::record::guard;
use serde::{Deserialize, Serialize};

use crate::program::{Function, MEMORY, Program};
use crate::stack::{Depth, Stack};

/// What the core puts on the stack before a handler runs: 26 words with the ones of the FPU, and one to align them.
const ENTRY: Depth = Depth { bytes: 27 * 4, is_open: false };
/// The place in the vector table of the first handler that is not for something that went wrong.
const FIRST_HANDLER: usize = 10;
/// How many urgencies there are in `firmware/src/interrupts.rs` and `watch.rs`: signals, drivers, the watch and the tasks.
/// An interrupt is only on top of what is less urgent, so there is one of each at the most.
const URGENCIES: usize = 4;

/// How many bytes of code each crate has in a program.
pub type Crates = BTreeMap<String, u64>;

/// The numbers of one build, in a form that a later one can be compared with.
#[derive(Serialize, Deserialize)]
pub struct Measure {
    pub image: Image,
    /// Of the firmware.
    pub crates: Crates,
    pub parts: BTreeMap<String, Part>,
}

/// The firmware, which is always there.
#[derive(Serialize, Deserialize)]
pub struct Image {
    pub flash: u64,
    /// Memory that is taken from the start on.
    pub memory: u64,
    pub stack: Layers,
    /// How much stack there is.
    pub room: u64,
    /// How much there is for what comes and goes.
    pub arena: u64,
    /// The most that an `async` function or block keeps while it waits.
    pub future: u64,
}

/// What is on the stack at the worst moment, the lowest first.
#[derive(Serialize, Deserialize)]
pub struct Layers {
    pub main: Depth,
    pub task: Depth,
    /// Which function the deepest task is.
    pub task_name: String,
    pub interrupts: Depth,
    pub panic: Depth,
}

/// A part that comes from the card.
#[derive(Serialize, Deserialize)]
pub struct Part {
    /// What the loader needs for its code, its tables and its data.
    pub memory: u64,
    /// On top of who calls it.
    pub stack: Depth,
    pub future: u64,
}

/// What was just built.
pub struct Programs {
    root: PathBuf,
    /// The memory of each part, by its name.
    parts: BTreeMap<String, u64>,
}

impl Layers {
    pub const fn all(&self) -> Depth {
        self.panic.on(self.interrupts).on(self.task).on(self.main)
    }
}

impl Programs {
    /// These are the builds of `cargo firmware` and `cargo modules`, so after them there is nothing to build.
    pub fn build() -> Result<Self, Box<dyn Error>> {
        let workspace = Workspace::find()?;
        run(workspace.build("oxiflipper-firmware").arg("--target-dir").arg(workspace.root.join("target")))?;
        let mut modules = Command::new(env::var_os("CARGO").unwrap_or("cargo".into()));
        run(modules.current_dir(&workspace.root).arg("modules").stdout(Stdio::null()))?;

        let mut parts = BTreeMap::new();
        for line in fs::read_to_string(workspace.root.join("target/modules/manifest"))?.lines() {
            if let ["module", name, _, image, zeros, _] = line.split(' ').collect::<Vec<_>>()[..] {
                parts.insert(name.to_owned(), image.parse::<u64>()? + zeros.parse::<u64>()?);
            }
        }
        Ok(Self { root: workspace.root, parts })
    }

    pub fn crates_of(&self, part: &str) -> Result<Crates, Box<dyn Error>> {
        if !self.parts.contains_key(part) {
            let names: Vec<_> = self.parts.keys().map(String::as_str).collect();
            return Err(format!("there is no part {part}, only {}", names.join(", ")).into());
        }
        Ok(crates(&self.part(part)?))
    }

    fn part(&self, name: &str) -> Result<Program, Box<dyn Error>> {
        self.read(&Path::new("target/modules/at-0").join(TARGET).join("release").join(name))
    }

    fn read(&self, path: &Path) -> Result<Program, Box<dyn Error>> {
        Program::read(&fs::read(self.root.join(path))?, &self.root)
    }
}

impl Measure {
    pub fn of(programs: &Programs) -> Result<Self, Box<dyn Error>> {
        let firmware = programs.read(&Path::new("target").join(TARGET).join("release/oxiflipper"))?;
        let mut parts = BTreeMap::new();
        for (name, memory) in &programs.parts {
            let program = programs.part(name)?;
            let stack = Stack::of(&program, is_panic);
            let stack = Depth::deepest(program.functions.iter().map(|function| stack.from(function.address)));
            parts.insert(name.clone(), Part { memory: *memory, stack, future: program.largest_future });
        }
        Ok(Self { image: image(&firmware)?, crates: crates(&firmware), parts })
    }
}

fn image(program: &Program) -> Result<Image, Box<dyn Error>> {
    let free = program.free.as_ref().ok_or("the firmware does not say where its stack is")?;
    let arena = program.arena.as_ref().ok_or("the firmware does not say where its arena is")?;
    Ok(Image {
        flash: program.flash,
        memory: free.start.saturating_sub(MEMORY),
        stack: layers(program),
        room: free.end.saturating_sub(guard(free.start.try_into()?).end.into()),
        arena: arena.end.saturating_sub(arena.start),
        future: program.largest_future,
    })
}

fn crates(program: &Program) -> Crates {
    let mut crates = Crates::new();
    for function in &program.functions {
        *crates.entry(owner(function.file.as_deref())).or_default() += function.size;
    }
    crates
}

/// The folder of the crate that has this file, or where else it is from.
fn owner(file: Option<&str>) -> String {
    let own = file.filter(|file| !file.starts_with('/') && !file.starts_with("target/"));
    match (own.and_then(|file| file.split_once("/src/")), file) {
        (Some((folder, _)), _) => folder.to_owned(),
        // The compiler describes no helper of its own.
        (None, Some(file)) if file.contains("/.cargo/") || file.starts_with("target/") => {
            "other people's crates".into()
        }
        _ => "Rust itself".to_owned(),
    }
}

fn is_panic(function: &Function) -> bool {
    ["core::panicking::panic_fmt", "rust_begin_unwind"].iter().any(|name| function.name.ends_with(name))
}

fn layers(program: &Program) -> Layers {
    let stack = Stack::of(program, is_panic);
    let main = program.handlers.first().copied().unwrap_or_default();
    // The executor calls a task through a pointer, so the deepest one is what nobody calls by its address.
    let tasks = program.functions.iter().filter(|function| {
        let address = function.address;
        !stack.is_called(address) && !program.handlers.contains(&address) && !is_panic(function)
    });
    let task = tasks.max_by_key(|task| stack.from(task.address).bytes);
    let panics = program.functions.iter().filter(|function| is_panic(function));
    Layers {
        main: stack.from(main),
        task: task.map(|task| stack.from(task.address)).unwrap_or_default(),
        task_name: task.map(|task| task.name.clone()).unwrap_or_default(),
        interrupts: interrupts(program, &stack),
        panic: Depth::deepest(panics.map(|function| stack.from(function.address))),
    }
}

/// The deepest that interrupts can go on top of each other. Which ones are equally urgent is not in the program, so it
/// takes the deepest of all.
fn interrupts(program: &Program, stack: &Stack) -> Depth {
    let is_handler = |address: &u64| {
        let handler = program.functions.iter().find(|function| function.address == *address);
        handler.is_some_and(|handler| !handler.name.starts_with("DefaultHandler"))
    };
    let handlers = program.handlers.iter().skip(FIRST_HANDLER).filter(|address| is_handler(address));
    let mut depths: Vec<_> = handlers.map(|address| stack.from(*address).on(ENTRY)).collect();
    depths.sort_by_key(|depth| Reverse(depth.bytes));
    depths.into_iter().take(URGENCIES).fold(Depth::default(), |all, one| one.on(all))
}
