// SPDX-License-Identifier: GPL-3.0-only

//! Puts the script engine on trial as it is on the device: its halves are files, and take turns in one place.
//! `cargo modules --example script_test` builds it, and scripts/script-test/run.py runs it in the emulator.
//!
//! The modules of scripts are not there yet. So a made-up `event_loop` and `gui` answer from here, and blocks that nobody
//! uses take the memory that the real ones will need. The files are in flash, because this has no driver of the card.

#![no_std]
#![no_main]

#[path = "script_test/host.rs"]
mod host;

use core::{alloc::Layout, convert::Infallible};

use cortex_m::asm;
use defmt_rtt as _;
use embassy_executor::InterruptExecutor;
use embassy_futures::yield_now;
use embassy_stm32::{
    interrupt,
    interrupt::{InterruptExt, Priority},
};
use embassy_time::{Duration, Instant};
use oxiflipper_modules::{Bytes, Refusal};
use oxiflipper_script::{CallId, Classes, Language, Object, PAGE, Part, Reading};
use panic_probe as _;

#[path = "../src/arena.rs"]
mod arena;
#[path = "../src/clock.rs"]
#[expect(dead_code, reason = "it has no date to put back")]
mod clock;
#[path = "../src/engine.rs"]
mod engine;
#[allow(dead_code, reason = "no area is opened here")]
#[path = "../src/loader.rs"]
mod loader;
#[allow(dead_code, reason = "it has no pictures")]
#[path = "trial/report.rs"]
mod report;
#[allow(dead_code, reason = "nobody asks who has it here")]
#[path = "../src/semaphore.rs"]
mod semaphore;
#[path = "../src/time.rs"]
mod time;

use arena::{Arena, Block};
use engine::{Engine, reader_for};
use host::{Host, Stop};
use report::Findings;

mod made {
    include!(concat!(env!("OUT_DIR"), "/modules.rs"));
}

/// What the page of a script has in memory while it runs.
const AREA: usize = 10_000;
/// The modules that `gui.js` loads, with all its views, as they were measured with another engine.
const MODULES: usize = 28_700;
/// What a script printed, when there is little room for it.
const PRINTED: usize = 2_000;
/// The least that `gui.js` may get.
const LEAST: usize = 16_000;
/// For a script that uses four parts of the library, which take 14 KB of it.
const WITH_LIBRARY: usize = 20_000;

/// The files of the made-up card.
pub const SCRIPTS: &[(&str, &str)] = &[
    ("gui.js", include_str!("../../crates/script/tests/scripts/modules/gui.js")),
    ("loads.js", include_str!("script_test/loads.js")),
    ("part.js", include_str!("script_test/part.js")),
    ("library.js", include_str!("script_test/library.js")),
    ("codes.js", include_str!("script_test/codes.js")),
    ("curves.js", include_str!("script_test/curves.js")),
    ("typed.ts", include_str!("script_test/typed.ts")),
    ("mixed.js", include_str!("script_test/mixed.js")),
    ("part.ts", include_str!("script_test/part.ts")),
];

/// The steps of the engine before everything else gets a turn.
const STEPS: u32 = 50;

static EXECUTOR: InterruptExecutor = InterruptExecutor::new();

#[interrupt]
fn LCD() {
    // SAFETY: only this interrupt calls it, and it is masked until `start`.
    unsafe { EXECUTOR.on_interrupt() }
}

#[cortex_m_rt::entry]
fn main() -> ! {
    let (peripherals, _) = clock::start();
    time::start(peripherals.LPTIM1, |_| {});
    interrupt::LCD.set_priority(Priority::P15);
    let spawner = EXECUTOR.start(interrupt::LCD);
    spawner.spawn(defmt::unwrap!(run()));
    loop {
        asm::wfi();
    }
}

#[embassy_executor::task]
async fn run() {
    let mut found = Findings;
    let arena = defmt::unwrap!(Arena::take());
    let all = arena.free();
    let area = block(&arena, AREA);
    gui(&arena, &mut found).await;
    loads(&arena, &mut found).await;
    library(&arena, &mut found).await;
    expressions(&arena, &mut found).await;
    curves(&arena, &mut found).await;
    types(&arena, &mut found).await;
    drop(area);
    found.check("bytes free after all of it", arena.free() as u32, all as u32);
    found.end();
}

/// `gui.js` goes through all its screens in the least memory that it may get, beside everything that it needs.
async fn gui(arena: &Arena, found: &mut Findings) {
    let free = arena.free();
    let mut engine = defmt::unwrap!(Engine::take(arena, &made::MANIFEST, Language::JavaScript));
    note(found, "bytes of the block while files are read", engine.size());
    let mut times = Times::default();
    let start = Instant::now();
    times.read(&mut engine, Read { name: "gui.js", names: None, is_first: true }).await;
    note(found, "ms to load the reader and to read gui.js", start.elapsed().as_millis() as usize);
    found.is("the block gets smaller", engine.shrink(LEAST));
    let modules = block(arena, MODULES);
    let printed = block(arena, PRINTED);
    note(found, "bytes that nobody needs then", arena.free());

    let mut host = Host::new(host::GUI);
    let is_over = run_to_end(&mut engine, &mut host, &mut times).await;
    found.is("gui.js comes to its end", is_over);
    found.is("it goes through all its screens", host.shown() == host::SCREENS);
    found.is("the dialog has what the last screen said", host.text() == b"You typed 137");
    note(found, "ms to load the runner", times.runner.as_millis() as usize);
    note(found, "us of its longest turn", times.longest.as_micros() as usize);
    drop((modules, printed, engine));
    found.check("bytes free after gui.js", arena.free() as u32, free as u32);
}

/// A function that the event loop calls loads another file each time. For that the reader comes, and the runner after it.
async fn loads(arena: &Arena, found: &mut Findings) {
    let mut engine = defmt::unwrap!(Engine::take(arena, &made::MANIFEST, Language::JavaScript));
    let mut times = Times::default();
    times.read(&mut engine, Read { name: "loads.js", names: None, is_first: true }).await;
    found.is("a script is not cut", !engine.shrink(1_000));
    found.is("the block gets smaller", engine.shrink(8_000));
    let mut host = Host::new(&[]);
    let is_over = run_to_end(&mut engine, &mut host, &mut times).await;
    found.is("loads.js comes to its end", is_over);
    found.check("files that it loaded", times.loads, 100);
    found.is("nothing was lost", host.text() == b"5050 25 three");
    note(found, "ms from load() to the script going on, the longest", times.swap.as_millis() as usize);
    let mut cut = Stored { file: &Stored::reader(Language::JavaScript).file[..5_000], at: 0 };
    let refused = matches!(engine.reader(Language::JavaScript, &mut cut).await, Err(Refusal::Cut));
    found.is("a half that is cut is refused", refused);
    let mut runner = defmt::unwrap!(engine.runner(&mut Stored::new("script_runner")).await.ok());
    let classes = Classes::new(host::CLASSES);
    found.is("the script is still there after that", runner.resume(&classes).is_some());
}

/// A script uses methods that are in files of our own, which come when it needs them.
async fn library(arena: &Arena, found: &mut Findings) {
    let mut engine = defmt::unwrap!(Engine::take(arena, &made::MANIFEST, Language::JavaScript));
    let mut times = Times::default();
    times.read(&mut engine, Read { name: "library.js", names: None, is_first: true }).await;
    found.is("the block gets smaller", engine.shrink(WITH_LIBRARY));
    let mut host = Host::new(&[]);
    let is_over = run_to_end(&mut engine, &mut host, &mut times).await;
    found.is("library.js comes to its end", is_over);
    found.is("the methods do what they say", host.text() == b"1,4,9 007 6 done");
    note(found, "ms for a part of the library, the longest", times.part.as_millis() as usize);
}

/// A script uses code for the chip that is a file of its own. It comes beside a block that had all the memory.
async fn expressions(arena: &Arena, found: &mut Findings) {
    let mut engine = defmt::unwrap!(Engine::take(arena, &made::MANIFEST, Language::JavaScript));
    let mut times = Times::default();
    times.read(&mut engine, Read { name: "codes.js", names: None, is_first: true }).await;
    let whole = engine.size();
    let mut host = Host::new(&[]);
    let is_over = run_to_end(&mut engine, &mut host, &mut times).await;
    found.is("codes.js comes to its end", is_over);
    found.is("the expressions find what they should", host.text() == b"12 <Garage>; <Gate> 3");
    note(found, "bytes that the code of the expressions took", whole - engine.size());
}

async fn curves(arena: &Arena, found: &mut Findings) {
    let mut engine = defmt::unwrap!(Engine::take(arena, &made::MANIFEST, Language::JavaScript));
    let mut times = Times::default();
    times.read(&mut engine, Read { name: "curves.js", names: None, is_first: true }).await;
    let whole = engine.size();
    let mut host = Host::new(&[]);
    let is_over = run_to_end(&mut engine, &mut host, &mut times).await;
    found.is("curves.js comes to its end", is_over);
    found.is("the curves and the dates are right", host.text() == b"0.5 1.4142135623730951 2026-12-26 10");
    note(found, "bytes that the code of the curves took", whole - engine.size());
}

/// Each language has a reader of its own. A script of one can load a file of the other, whichever it is.
async fn types(arena: &Arena, found: &mut Findings) {
    let mut engine = defmt::unwrap!(Engine::take(arena, &made::MANIFEST, Language::TypeScript));
    note(found, "bytes of the block with types", engine.size());
    let mut times = Times::default();
    times.read(&mut engine, Read { name: "typed.ts", names: None, is_first: true }).await;
    let mut host = Host::new(&[]);
    let is_over = run_to_end(&mut engine, &mut host, &mut times).await;
    found.is("typed.ts comes to its end", is_over);
    found.is("types change nothing", host.text() == b"a2,b4");
    drop(engine);

    let mut engine = defmt::unwrap!(Engine::take(arena, &made::MANIFEST, Language::JavaScript));
    times.read(&mut engine, Read { name: "mixed.js", names: None, is_first: true }).await;
    let mut host = Host::new(&[]);
    let is_over = run_to_end(&mut engine, &mut host, &mut times).await;
    found.is("mixed.js comes to its end", is_over);
    found.is("it uses a file with types", host.text() == b"42 8");
}

/// A file that a script wants.
struct Read<'n> {
    name: &'n str,
    names: Option<Object>,
    is_first: bool,
}

/// How long some things took, at the longest.
#[derive(Default)]
struct Times {
    runner: Duration,
    longest: Duration,
    swap: Duration,
    part: Duration,
    loads: u32,
}

impl Times {
    async fn read(&mut self, engine: &mut Engine<'_>, wanted: Read<'_>) {
        let language = Language::of(wanted.name.as_bytes());
        let mut reader = defmt::unwrap!(engine.reader(language, &mut Stored::reader(language)).await.ok());
        if wanted.is_first {
            defmt::unwrap!(reader.prepare().ok());
        }
        let source = SCRIPTS.iter().find(|(name, _)| *name == wanted.name).map_or(&[][..], |file| file.1.as_bytes());
        let mut file = defmt::unwrap!(reader.open(wanted.name.as_bytes(), wanted.names));
        loop {
            match file.door().read(STEPS) {
                Reading::Paused => yield_now().await,
                Reading::Page(at) => {
                    let rest = source.get(at as usize..).unwrap_or_default();
                    file.door().give(&rest[..rest.len().min(PAGE)]);
                }
                Reading::Done => break,
            }
        }
    }
}

/// What the runner begins with.
enum Next {
    /// The first file.
    Start,
    /// A file that this call waits for.
    File(CallId),
    /// Where the script was.
    On,
}

/// Runs the script whose first file was read. It says whether it came to its end without an error.
async fn run_to_end(engine: &mut Engine<'_>, host: &mut Host, times: &mut Times) -> bool {
    let classes = Classes::new(host::CLASSES);
    classes.use_device(&host::DEVICE);
    let mut next = Next::Start;
    let mut since = Instant::now();
    loop {
        let start = Instant::now();
        let mut runner = defmt::unwrap!(engine.runner(&mut Stored::new("script_runner")).await.ok());
        times.runner = times.runner.max(start.elapsed());
        let mut opened = defmt::unwrap!(runner.resume(&classes));
        let script = opened.door();
        match next {
            Next::Start => {
                for part in Part::ALL {
                    script.offer(part, true);
                }
                script.start();
            }
            Next::File(call) => {
                let file = script.start();
                host.loads(file, call);
                times.swap = times.swap.max(since.elapsed());
            }
            Next::On => {}
        }
        let stop = loop {
            let start = Instant::now();
            let stop = host.turn(script, STEPS);
            times.longest = times.longest.max(start.elapsed());
            match stop {
                Stop::Paused => yield_now().await,
                Stop::Needs(part) => {
                    let start = Instant::now();
                    loop {
                        match engine::bring_part(&made::MANIFEST, script, part, &mut Stored::new(part.file())).await {
                            Ok(true) => break,
                            Ok(false) => _ = script.run(STEPS),
                            Err(_) => return false,
                        }
                    }
                    times.part = times.part.max(start.elapsed());
                }
                stop => break stop,
            }
        };
        if !matches!(stop, Stop::Load(..) | Stop::NeedsCode(_)) {
            return matches!(stop, Stop::Over);
        }
        while !script.ready_to_read() {
            script.run(STEPS);
        }
        let names = script.values().and_then(|values| values.argument(1).ok());
        drop(opened);
        match stop {
            Stop::Load(name, call) => {
                times.loads += 1;
                since = Instant::now();
                times.read(engine, Read { name, names, is_first: false }).await;
                next = Next::File(call);
            }
            Stop::NeedsCode(code) => {
                if engine.bring(code, &mut Stored::new(code.module())).await.is_err() {
                    return false;
                }
                next = Next::On;
            }
            _ => {}
        }
    }
}

fn block(arena: &Arena, size: usize) -> Block<'_> {
    defmt::unwrap!(Layout::from_size_align(size, 8).ok().and_then(|layout| arena.block(layout)))
}

/// A number to read, and not to judge.
fn note(found: &mut Findings, what: &str, number: usize) {
    found.check(what, number as u32, number as u32);
}

/// A file that is there at once, however much of it is asked for.
struct Stored {
    file: &'static [u8],
    at: usize,
}

impl Stored {
    fn new(name: &str) -> Self {
        Self {
            file: made::FILES
                .iter()
                .find(|(other, _)| other.strip_suffix(".mod") == Some(name))
                .map_or(&[], |(_, file)| file),
            at: 0,
        }
    }

    fn reader(language: Language) -> Self {
        Self::new(reader_for(language))
    }
}

impl Bytes for Stored {
    type Error = Infallible;

    async fn read(&mut self, into: &mut [u8]) -> Result<usize, Infallible> {
        let left = &self.file[self.at..];
        let count = into.len().min(left.len());
        into[..count].copy_from_slice(&left[..count]);
        self.at += count;
        Ok(count)
    }
}
