// SPDX-License-Identifier: GPL-3.0-only

//! Counts the instructions that the script engine takes for a script or for a session: the longest step, and all of it. It
//! runs in the emulator, which has the instructions of a Cortex-M4 and not its time, so it says how long a step can get,
//! and how one version compares with another. The chip takes more than one cycle for many instructions.
//!
//! ```sh
//! export RUSTFLAGS="-C target-cpu=cortex-m4 -C link-arg=-Tlink.ld"
//! cargo build --locked --release --manifest-path tools/script-count/Cargo.toml --target-dir target/script-count \
//!     --target thumbv7em-none-eabihf
//! tools/script-count/run.sh 48 crates/script/tests/sessions/gui.session    # KB of memory for the script, and files
//! ```
//!
//! The program has 192 KB of memory, as the firmware, so a script gets 160 KB here at most.

#![no_std]
#![no_main]

extern crate alloc;

mod emulator;
mod shell;

use alloc::format;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;
use core::fmt::Write;
use core::hint::black_box;

use emulator::{Terminal, timer};
use oxiflipper_script::{Event, Reader, Reading, Script};
use shell::world::{self, Broken, Name, Pace, Session, World};

/// Where the files of a session are.
const SCRIPTS: &str = "crates/script/tests/scripts/";
/// The steps of a turn when all of a script is counted, so that going in and out of the engine hardly counts.
const MANY: u32 = 1000;

/// How many ticks some calls took.
#[derive(Default)]
struct Tally {
    all: u64,
    most: u64,
    calls: u32,
}

impl Tally {
    fn of<T>(&mut self, work: impl FnOnce() -> T) -> T {
        let start = timer::now();
        let value = black_box(work());
        let took = timer::now() - start;
        self.all += took;
        self.most = self.most.max(took);
        self.calls += 1;
        value
    }
}

struct Count {
    steps: u32,
    read: Tally,
    run: Tally,
}

impl Pace for Count {
    fn read(&mut self, script: &mut Script<World>, reader: &mut Reader) -> Reading {
        let steps = self.steps;
        self.read.of(|| script.read(reader, steps))
    }

    fn run(&mut self, script: &mut Script<World>) -> Event<Name, Broken> {
        let steps = self.steps;
        self.run.of(|| script.run(steps))
    }
}

/// Runs a script from its start for so many steps at a time, and says how it ended.
fn count(path: &str, memory: usize, steps: u32) -> (Count, String) {
    let text = if path.ends_with(".session") {
        String::from_utf8_lossy(&emulator::file(path)).into_owned()
    } else {
        format!("script {path}\n")
    };
    let folder = if path.ends_with(".session") { SCRIPTS } else { "" };
    let mut count = Count { steps, read: Tally::default(), run: Tally::default() };
    let open = |name: &str| emulator::file(&format!("{folder}{name}"));
    let record = world::run(Session::parse(&text), &open, &mut vec![0; memory], &mut count);
    let end = record.end.lines().next().unwrap_or_default().chars().take(60).collect();
    (count, end)
}

fn main() {
    let line = emulator::arguments();
    let words: Vec<&str> = line.split(' ').skip(1).collect();
    let [size, path] = words[..] else { panic!("how many KB of memory, and a file") };
    let memory = size.parse::<usize>().expect("a number of KB") * 1024;
    // How many ticks 200,000 instructions take.
    let ticks = timer::ticks_of_instructions(100_000);
    let instructions = |taken: u64| taken * 200_000 / ticks;
    let (longest, _) = count(path, memory, 1);
    let (most_read, most_run) = (instructions(longest.read.most), instructions(longest.run.most));
    let steps = longest.run.calls;
    let (whole, end) = count(path, memory, MANY);
    let (read, run) = (instructions(whole.read.all), instructions(whole.run.all));
    let name = path.rsplit('/').next().unwrap_or(path);
    writeln!(
        Terminal,
        "{name} in {size} KB: reading {read}, one step {most_read} at most; running {run}, one step {most_run} at most, \
         {steps} turns; = {end}"
    )
    .ok();
}
