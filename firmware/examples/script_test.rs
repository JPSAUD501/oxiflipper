// SPDX-License-Identifier: GPL-3.0-only

//! Puts scripts on trial as they are on the device: the engine of the area on its own stack, its halves and its modules as
//! files that come when they are needed, and a card with the script. `cargo modules --example script_test` builds it, and
//! scripts/script-test/run.py runs it in the emulator.
//!
//! The card is made up, in the memory, and so are the pins. The code is in the flash, as if the card took no time.

#![no_std]
#![no_main]

use core::{
    cell::{Cell, RefCell},
    convert::Infallible,
    mem::MaybeUninit,
    pin::pin,
    task::{Context, Poll},
};

use cortex_m::asm;
use defmt_rtt as _;
use embassy_executor::InterruptExecutor;
use embassy_futures::select::{Either, select};
use embassy_stm32::{
    interrupt,
    interrupt::{InterruptExt, Priority},
};
use embassy_sync::blocking_mutex::CriticalSectionMutex;
use embassy_time::{Instant, Timer};
use oxiflipper_app::{Hears, Progress, Tell};
use oxiflipper_area_scripts::{
    END, Found, Run, Said, Scripts, Uses, Work, Wrong,
    engine::{Console, Drivers, Engine, Lent, PATHS, Ports, Standing},
};
use oxiflipper_design::{Line, Signal};
use oxiflipper_modules::{Beside, Listed, Source};
use oxiflipper_ports::{
    Battery, Charge, Clock, Desk, Drives, Files, Folder, Holder, ImageSlot, NoneLeft, Permit, Person, Pin, PinSet,
    Pins, Pull, Random, Sheet, Sign, Stand, Stop, Taken, Use, serve,
};
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_services::calendar::Stamp;
use oxiflipper_storage::{BLOCK, Block as OnCard, Blocks, Fault, Storage};
use oxiflipper_ui::{Ending, Language};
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
#[path = "../src/stand.rs"]
mod stand;
#[path = "../src/time.rs"]
mod time;

use arena::Arena;
use engine::{InArena, Shelf};
use report::Findings;
use stand::Stack;

mod made {
    include!(concat!(env!("OUT_DIR"), "/modules.rs"));
}

/// The stack of the engine, as the firmware has it.
const STACK: usize = 6 * 1024 / 4;

/// What else is in the arena: the rooms of Home and of the area, and the session of a program that is connected.
const HOME: usize = 5_148;
const AREA: usize = size_of::<Scripts>();
const SESSION: usize = 16_794;

/// The files of the made-up card.
const SCRIPTS: &[(&str, &str)] = &[
    ("codes.js", include_str!("script_test/codes.js")),
    ("curves.js", include_str!("script_test/curves.js")),
    ("files.js", include_str!("script_test/files.js")),
    ("gui.js", include_str!("../../crates/script/tests/scripts/modules/gui.js")),
    ("library.js", include_str!("script_test/library.js")),
    ("loads.js", include_str!("script_test/loads.js")),
    ("mixed.js", include_str!("script_test/mixed.js")),
    ("part.js", include_str!("script_test/part.js")),
    ("part.ts", include_str!("script_test/part.ts")),
    ("pins.js", include_str!("script_test/pins.js")),
    ("typed.ts", include_str!("script_test/typed.ts")),
    ("endless.js", "while (true) {}"),
    ("bill.js", include_str!("../../assets/card/apps/Scripts/Examples/Split the bill.js")),
    ("display.js", "require(\"gui\"); delay(60000);"),
    ("radio.js", "require(\"subghz\"); delay(60000);"),
    ("serial.js", "require(\"serial\"); delay(60000);"),
    ("held.js", "require(\"gpio\"); delay(60000);"),
    ("storage.js", "require(\"storage\"); delay(60000);"),
];

/// Each of these runs to its end, and this is what it says.
const SAYS: &[(&str, &str)] = &[
    ("library.js", "1,4,9 007 6 done"),
    ("typed.ts", "a2,b4"),
    ("mixed.js", "42 8"),
    ("loads.js", "5050 25 three"),
    ("files.js", "101 99 290 false"),
    ("pins.js", "500 of 1000"),
];

/// The code that these need beside them is so much that they only run while nothing else is in the arena.
const LARGE: &[(&str, &str)] =
    &[("codes.js", "12 <Garage>; <Gate> 3"), ("curves.js", "0.49999999999999994 1.4142135623730951")];

/// Each of these waits, with the module that it asked for.
const WAITS: &[&str] = &["display.js", "held.js", "serial.js", "radio.js"];

/// These do too, but only while no program is connected.
const WAITS_ALONE: &[&str] = &["storage.js", "gui.js"];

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
    let arena: &'static Arena = defmt::unwrap!(cortex_m::singleton!(: Arena = defmt::unwrap!(Arena::take())));
    let desks: &'static [Desk; 1] = defmt::unwrap!(cortex_m::singleton!(: [Desk; 1] = [Desk::new()]));
    let sheet: &'static Sheet = defmt::unwrap!(cortex_m::singleton!(: Sheet = Sheet::new()));
    // It is made where it stays, because there is no room on the stack to move it.
    let mut storage = RefCell::new(Storage::new(&CARD));
    defmt::unwrap!(storage.get_mut().format("TRIAL", 1, &mut |_| {}).await.ok());
    let served = [&desks[0]];
    let card = serve(async || storage.borrow_mut(), &served, sheet, &Ticking);
    select(all(arena, &desks[0]), card).await;
}

/// How a script came to its end.
struct Came {
    ending: Ending,
    wrong: bool,
    /// How often a file with code was opened.
    opened: u32,
}

struct Trial {
    engine: &'static mut Engine<InArena<InFlash>>,
    stack: &'static mut Stack<STACK>,
    console: &'static Console,
    standing: &'static mut Standing,
    images: ImageSlot<'static>,
    desk: &'static Desk,
    told: Told,
    turn: u32,
}

async fn all(arena: &'static Arena, desk: &'static Desk) {
    let mut found = Findings;
    for (name, text) in SCRIPTS {
        defmt::unwrap!(put(desk, name, text.as_bytes()).await.ok());
    }
    let stack = lasting(arena, Stack::<STACK>::new);
    let machine = InArena::new(arena, &made::MANIFEST, InFlash);
    let engine = lasting(arena, || Engine::new(machine, &DEVICE));
    let stored = Some(lasting(arena, RefCell::default).borrow_mut());
    let wired = Some(lasting(arena, RefCell::default).borrow_mut());
    engine.lend(Lent { stored, wired, typing: Some(lasting(arena, RefCell::default).borrow_mut()) });
    let console = lasting(arena, Console::default);
    let (standing, images) = (lasting(arena, Standing::default), ImageSlot::new());
    let mut trial = Trial { engine, stack, console, standing, images, desk, told: Told::default(), turn: 0 };

    for (name, says) in LARGE {
        found.is(name, trial.says(name, says).await.is_some());
    }
    let _others = defmt::unwrap!(arena.block(layout(HOME + AREA)));
    let free = arena.free();
    found.note("bytes of the arena for a script and its engine", free as u32);
    for (name, says) in SAYS {
        let opened = trial.says(name, says).await;
        found.is(name, opened.is_some());
        if *name == "pins.js" {
            found.check("files of code for 1000 reads of a pin", opened.unwrap_or(0), 4);
        }
        found.check("bytes free after it", arena.free() as u32, free as u32);
    }

    let start = Instant::now();
    let came = trial.runs("endless.js", 300).await;
    found.is("a script that never ends is stopped", came.ending == Ending::Stopped);
    found.is("at once", start.elapsed().as_millis() < 350);
    trial.ends().await;

    waits(&mut trial, WAITS, &mut found).await;
    waits(&mut trial, WAITS_ALONE, &mut found).await;
    let session = arena.block(layout(SESSION));
    found.is("there is room for a program", session.is_some());
    waits(&mut trial, WAITS, &mut found).await;
    let came = trial.runs("bill.js", 1_000).await;
    found.is("a script with a screen runs beside it", came.ending == Ending::Stopped && !came.wrong);
    trial.ends().await;
    drop(session);

    trial.is_dropped("loads.js").await;
    found.check("bytes free after one that was dropped", arena.free() as u32, free as u32);
    let came = trial.runs("loads.js", 60_000).await;
    found.is("the next one runs", came.ending == Ending::Done && trial.printed().await.as_str() == "5050 25 three");

    let left = trial.stack.left();
    found.note("bytes of the stack that were never used", left as u32);
    found.is("the stack has some left", left >= 256);
    found.end();
}

async fn waits(trial: &mut Trial, names: &[&str], found: &mut Findings) {
    for name in names {
        let came = trial.runs(name, 500).await;
        found.is(name, came.ending == Ending::Stopped && !came.wrong);
        trial.ends().await;
    }
}

impl Trial {
    /// Does this, for as many milliseconds at most.
    async fn does(&mut self, work: Work, most: u64) -> Ending {
        let Self { engine, stack, console, standing, images, desk, told, .. } = self;
        let (stop, mut pins) = (Stop::new(), Steps::default());
        let does = stack.run(|here| {
            let mut ports = Ports {
                files: Files::new(*desk),
                images: Some(&*images),
                clock: &Ticking,
                paths: PATHS,
                battery: &Full,
                random: &Dice,
                person: &Nobody,
                name: "Oxi",
                language: Language::English,
                console: Some(console),
                standing,
                here: Stand::new(here, &stop),
                drivers: Drivers { permit: Some(&Yes), pins: Some(&mut pins), ..Drivers::default() },
            };
            engine.work(&work, &mut ports, &|| None, &Tell::new(&*told))
        });
        let mut does = pin!(does);
        match select(&mut does, Timer::after_millis(most)).await {
            Either::First(ending) => ending,
            Either::Second(()) => {
                stop.stop();
                does.await
            }
        }
    }

    async fn runs(&mut self, name: &str, most: u64) -> Came {
        self.told.wrong.take();
        OPENED.lock(|opened| opened.set(0));
        let work = self.next(name);
        let ending = self.does(work, most).await;
        let wrong = self.told.wrong.take();
        if let Some(wrong) = &wrong {
            defmt::warn!("{=str}: line {=u32}", name, wrong.line);
        }
        Came { ending, wrong: wrong.is_some(), opened: OPENED.lock(|opened| opened.get()) }
    }

    /// How many files with code it took, if it came to its end and printed this.
    async fn says(&mut self, name: &str, says: &str) -> Option<u32> {
        let came = self.runs(name, 60_000).await;
        let is_done = came.ending == Ending::Done && !came.wrong && self.printed().await.as_str() == says;
        // One that did not get there would still have the engine.
        self.ends().await;
        is_done.then_some(came.opened)
    }

    fn next(&mut self, name: &str) -> Work {
        self.turn += 1;
        let mut path = Line::default();
        _ = core::fmt::Write::write_fmt(&mut path, format_args!("/ext/{name}"));
        Work::Run(Run {
            path,
            turn: self.turn,
            is_new: true,
            is_sure: true,
            uses: Uses::ALL,
            said: Said::default(),
            typed: Line::default(),
            look: END,
        })
    }

    async fn ends(&mut self) {
        self.does(Work::End, 1_000).await;
    }

    /// The task goes away in the middle of it.
    async fn is_dropped(&mut self, name: &str) {
        let work = self.next(name);
        select(self.does(work, 60_000), Timer::after_millis(50)).await;
        self.ends().await;
    }

    /// All that the last script printed.
    async fn printed(&mut self) -> Line {
        self.told.text.take();
        self.does(Work::Printed { from: END }, 1_000).await;
        self.told.text.take()
    }
}

fn layout(size: usize) -> core::alloc::Layout {
    defmt::unwrap!(core::alloc::Layout::from_size_align(size, 8).ok())
}

/// Memory that never goes back, as whoever starts the jobs has it.
#[allow(clippy::mut_from_ref, reason = "each call takes a block of its own")]
fn lasting<T>(arena: &'static Arena, make: impl FnOnce() -> T) -> &'static mut T {
    let place = defmt::unwrap!(arena.block(core::alloc::Layout::new::<T>())).keep().cast::<MaybeUninit<T>>();
    // SAFETY: the block is as large as this and lies as it has to, and it never goes back.
    unsafe { &mut *place.as_ptr() }.write(make())
}

async fn put(desk: &'static Desk, name: &str, bytes: &[u8]) -> Result<(), oxiflipper_storage::Error> {
    let mut files = Files::new(desk);
    let mut saving = files.save(Folder::CARD.path(name)?).await?;
    for piece in bytes.chunks(256) {
        saving.write(piece).await?;
    }
    saving.finish().await
}

/// What the engine told.
#[derive(Default)]
struct Told {
    wrong: RefCell<Option<Wrong>>,
    text: RefCell<Line>,
}

impl Hears<Found> for Told {
    fn poll_fact(&self, _: &mut Context<'_>, fact: &mut Option<Found>) -> Poll<()> {
        match fact {
            Some(Found::Wrong(wrong)) => self.wrong.borrow_mut().clone_from(&Some(wrong.clone())),
            Some(Found::Text(piece)) => _ = core::fmt::Write::write_str(&mut *self.text.borrow_mut(), piece.as_str()),
            _ => {}
        }
        *fact = None;
        Poll::Ready(())
    }

    fn progress(&self, _: Progress) {}
}

/// Only the files of the engine, because all of them together are larger than the flash.
static ENGINE: [(&str, &[u8]); count()] = {
    let (mut all, mut at, mut count) = ([("", [].as_slice()); count()], 0, 0);
    while at < made::FILES.len() {
        if is_of_engine(made::FILES[at].0) {
            all[count] = made::FILES[at];
            count += 1;
        }
        at += 1;
    }
    all
};

const fn count() -> usize {
    let (mut at, mut count) = (0, 0);
    while at < made::FILES.len() {
        count += is_of_engine(made::FILES[at].0) as usize;
        at += 1;
    }
    count
}

/// Nothing here asks for those that are left out.
const fn is_of_engine(name: &str) -> bool {
    match name.as_bytes() {
        b"script_blebeacon"
        | b"script_i2c"
        | b"script_notification"
        | b"script_tests"
        | b"script_badusb"
        | b"script_usbdisk" => false,
        name => matches!(
            name,
            [b's', b'c', b'r', b'i', b'p', b't', b'_', ..] | [.., b'.', b'j', b's', b'.', b'm', b'o', b'd']
        ),
    }
}

/// The code, which is there at once, however much of it is asked for.
struct InFlash;

struct Stored {
    file: &'static [u8],
    at: usize,
}

static OPENED: CriticalSectionMutex<Cell<u32>> = CriticalSectionMutex::new(Cell::new(0));

impl Shelf for InFlash {
    type Error = Infallible;

    fn open<T>(
        &self,
        _: Stand<'_>,
        listed: &'static Listed,
        reads: impl FnOnce(&mut dyn Source<Error = Infallible>) -> T,
    ) -> Result<T, ProblemCode> {
        OPENED.lock(|opened| opened.set(opened.get() + 1));
        let file = ENGINE.iter().find(|(name, _)| *name == listed.name).ok_or(ProblemCode::NotFound)?.1;
        Ok(reads(&mut Stored { file, at: 0 }))
    }
}

impl Source for Stored {
    type Error = Infallible;

    fn read(&mut self, into: &mut [u8], beside: Beside<'_>) -> Result<usize, Infallible> {
        while beside() {}
        let left = &self.file[self.at..];
        let count = into.len().min(left.len());
        into[..count].copy_from_slice(&left[..count]);
        self.at += count;
        Ok(count)
    }
}

/// A card that only has the blocks in which there is something.
struct Sparse {
    numbers: [Option<u32>; Self::MOST],
    blocks: [OnCard; Self::MOST],
}

impl Sparse {
    const MOST: usize = 52;
    /// 64 MB.
    const COUNT: u32 = 128 * 1024;

    const fn new() -> Self {
        Self { numbers: [None; Self::MOST], blocks: [[0; BLOCK]; Self::MOST] }
    }

    fn write_one(&mut self, number: u32, block: &OnCard) -> Result<(), Fault> {
        let there = self.numbers.iter().position(|one| *one == Some(number));
        if *block == [0; BLOCK] {
            if let Some(at) = there {
                self.numbers[at] = None;
            }
            return Ok(());
        }
        let at = there.or_else(|| self.numbers.iter().position(Option::is_none)).ok_or(Fault::Damaged)?;
        (self.numbers[at], self.blocks[at]) = (Some(number), *block);
        Ok(())
    }
}

struct Shared(CriticalSectionMutex<RefCell<Sparse>>);

static CARD: Shared = Shared(CriticalSectionMutex::new(RefCell::new(Sparse::new())));

impl Blocks for &Shared {
    fn start(&mut self) -> Result<(), Fault> {
        Ok(())
    }

    fn count(&self) -> u32 {
        Sparse::COUNT
    }

    fn read(&mut self, first: u32, into: &mut [OnCard]) -> Result<(), Fault> {
        for (number, place) in (first..).zip(into) {
            self.0.lock(|card| {
                let card = card.borrow();
                let there = card.numbers.iter().position(|one| *one == Some(number));
                *place = there.map_or([0; BLOCK], |at| card.blocks[at]);
            });
        }
        Ok(())
    }

    fn write(&mut self, first: u32, from: &[OnCard]) -> Result<(), Fault> {
        (first..)
            .zip(from)
            .try_for_each(|(number, block)| self.0.lock(|card| card.borrow_mut().write_one(number, block)))
    }

    fn zero(&mut self, first: u32, count: u32) -> Result<(), Fault> {
        self.0.lock(|card| {
            for number in &mut card.borrow_mut().numbers {
                number.take_if(|number| (first..first + count).contains(number));
            }
        });
        Ok(())
    }
}

/// It is always the same moment here, three hours before that in UTC.
static DEVICE: oxiflipper_script::Device =
    oxiflipper_script::Device { random: || 7, now: || Some(1_798_292_730_007), ahead: |_| -180 };

struct Ticking;

impl Clock for Ticking {
    fn now(&self) -> u64 {
        Instant::now().as_millis()
    }

    fn date(&self) -> Stamp {
        Stamp::EARLIEST
    }

    fn poll_until(&self, cx: &mut Context<'_>, moment: u64) -> Poll<()> {
        if Clock::now(self) >= moment {
            return Poll::Ready(());
        }
        let moment = Instant::from_millis(moment) + embassy_time::Duration::from_ticks(1);
        embassy_time_driver::schedule_wake(moment.as_ticks(), cx.waker());
        Poll::Pending
    }
}

struct Yes;

impl Permit for Yes {}

struct Full;

impl Battery for Full {
    fn charge(&self) -> Charge {
        Charge { percent: Some(100), is_charging: false }
    }
}

struct Dice;

impl Random for Dice {
    fn fill(&self, bytes: &mut [u8]) -> Result<(), NoneLeft> {
        bytes.fill(4);
        Ok(())
    }
}

struct Nobody;

impl Person for Nobody {
    fn signal(&self, _: Signal) {}

    fn own(&self, _: Sign) {}

    fn quiet(&self) {}
}

/// Pins whose level is another one each time that somebody looks.
#[derive(Default)]
struct Steps(Cell<u32>);

impl Pins for Steps {
    fn uses(&self) -> [Use; Pin::PLACES] {
        [Use::Free; Pin::PLACES]
    }

    fn user(&self) -> Option<Holder> {
        None
    }

    fn take(&mut self, _: PinSet, _: bool) -> Result<(), Taken> {
        Ok(())
    }

    fn drive(&mut self, _: Pin, _: Drives) {}

    fn listen(&mut self, _: Pin, _: Pull) {}

    fn is_high(&self, _: Pin) -> bool {
        self.0.set(self.0.get() + 1);
        self.0.get().is_multiple_of(2)
    }

    fn changes(&self, _: Pin) -> u32 {
        0
    }

    fn stays(&mut self, _: Pin, _: &mut [u32]) -> usize {
        0
    }

    fn poll_volts(&mut self, _: &mut Context<'_>, _: Pin) -> Poll<Option<u16>> {
        Poll::Ready(None)
    }

    fn lost(&self) -> Option<Taken> {
        None
    }

    fn rest(&mut self) {}
}
