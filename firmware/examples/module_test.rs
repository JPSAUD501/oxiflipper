// SPDX-License-Identifier: GPL-3.0-only

//! Puts the loader on trial: files that are not of this build, parts that a person opens and that do their works, and the
//! memory after them. `cargo modules --example module_test` builds it, and scripts/module-test/run.py runs it in the
//! emulator.
//!
//! The shell is the one of the device, with two areas that are on the card. The files of the parts that are opened are in
//! flash here, and whatever the works would do on the outside only goes to memory.

#![no_std]
#![no_main]

use core::{
    alloc::Layout,
    future::{Future, ready},
    mem::MaybeUninit,
};

use cortex_m::asm;
use defmt_rtt as _;
use embassy_executor::InterruptExecutor;
use embassy_futures::{
    select::{Either, select},
    yield_now,
};
use embassy_stm32::{
    interrupt,
    interrupt::{InterruptExt, Priority},
};
use embassy_time::{Duration, Instant};
use oxiflipper_hash::sha256;
use oxiflipper_modules::{ALIGN, Beside, Ground, Refusal, Source, read};
use oxiflipper_ports::Stand;
use oxiflipper_storage::Error;
use panic_probe as _;

#[path = "../src/arena.rs"]
mod arena;
#[path = "../src/clock.rs"]
#[expect(dead_code, reason = "it has no date to put back")]
mod clock;
#[path = "module_test/device.rs"]
mod device;
#[path = "../src/errand.rs"]
mod errand;
#[path = "../src/loader.rs"]
mod loader;
#[path = "module_test/outside.rs"]
mod outside;
#[path = "trial/report.rs"]
mod report;
#[path = "../src/rooms.rs"]
#[allow(dead_code, reason = "its areas stay in memory here")]
mod rooms;
#[path = "../src/semaphore.rs"]
#[expect(dead_code, reason = "nobody asks who has it here")]
mod semaphore;
#[path = "../src/slips.rs"]
mod slips;
#[path = "../src/stand.rs"]
mod stand;
#[path = "module_test/store.rs"]
mod store;
#[path = "../src/time.rs"]
mod time;

use arena::Arena;
use device::{Bench, Device, Done};
use errand::errand;
use loader::Loaded;
use report::Findings;
use store::Store;

mod made {
    include!(concat!(env!("OUT_DIR"), "/modules.rs"));
}

/// Those that the trial opens. The flash has no room for all that there are.
static FILES: [(&str, &[u8]); 3] = [file("badusb.mod"), file("badusb-script.mod"), file("pins.mod")];

/// It is empty when `cargo modules` did not build this.
const fn file(name: &'static str) -> (&'static str, &'static [u8]) {
    const fn is_same(one: &[u8], other: &[u8]) -> bool {
        match (one, other) {
            ([], []) => true,
            ([a, one @ ..], [b, other @ ..]) => *a == *b && is_same(one, other),
            _ => false,
        }
    }
    let mut at = 0;
    while at < made::FILES.len() {
        if is_same(made::FILES[at].0.as_bytes(), name.as_bytes()) {
            return (name, made::FILES[at].1);
        }
        at += 1;
    }
    (name, &[])
}

pub fn opened() -> impl Iterator<Item = &'static str> {
    FILES.iter().map(|(name, _)| *name)
}

/// The second core does not run here, so what these two take of its memory is more for the stack. With both areas in one
/// program that has to be deeper than the one of the firmware.
#[unsafe(link_section = ".shared")]
static mut ROOM: device::Room = device::Room::uninit();
#[unsafe(link_section = ".beyond")]
static mut DONE: MaybeUninit<[Done; 2]> = MaybeUninit::uninit();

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
    let store: &'static Store = defmt::unwrap!(cortex_m::singleton!(: Store = Store::new(arena)));
    arena.has_spare(&store.shelves);
    let mut found = Findings;
    let all = arena.free();
    // In the emulator it starts as zeros, and on the chip as anything.
    spoil(arena);
    refuse(arena, &mut found).await;
    found.check("bytes free after all that was refused", arena.free() as u32, all as u32);

    let mut fresh = [[0; 32]; FILES.len()];
    for (hash, what) in fresh.iter_mut().zip(opened()) {
        *hash = just_loaded(arena, what).await;
    }
    let bench = defmt::unwrap!(cortex_m::singleton!(: Bench = Bench::new(arena)));
    select(select(bench.works(), store.run()), use_all(store, bench, &mut found)).await;
    let mut is_new = true;
    for (hash, what) in fresh.iter().zip(opened()) {
        is_new &= *hash == just_loaded(arena, what).await;
    }
    found.is("nothing of a part is left when it is loaded again", is_new);
    found.end();
}

/// Uses both areas with their code in flash, and then twice with their code from the files.
async fn use_all(store: &'static Store, bench: &Bench, found: &mut Findings) {
    // SAFETY: nothing else names them, and the only task comes here once.
    let (room, done) = unsafe { ((&raw mut ROOM).as_mut_unchecked(), (&raw mut DONE).as_mut_unchecked()) };
    let [wanted, done] = done.write(Default::default());
    let mut device = Device::new(room, store, bench);
    let all = store.arena.free();
    device.does_all(wanted).await;
    found.is("the script was typed from flash", wanted.typed.as_str() == "Hi 5\n");
    found.is("the pin was high as long as OK was down", wanted.levels == [false, true, false]);
    wanted.pictures.iter().for_each(|picture| found.keep(picture));

    store.is_on_card.set(true);
    for (types, drives, shows) in [
        ("a part types the same", "a part drives the pin the same", "a part shows the same"),
        ("it types the same again", "it drives the pin the same again", "it shows the same again"),
    ] {
        device.does_all(done).await;
        found.is(types, done.typed == wanted.typed);
        found.is(drives, done.levels == wanted.levels);
        found.is(shows, done.pictures == wanted.pictures);
        found.is("the last part is kept", opened().last().is_some_and(|last| store.is_here(last)));
        store.shelves.0.forget_codes();
        spoil(store.arena);
    }
    found.check("parts that were loaded", store.loads.get(), 6);
    found.check("bytes free after all parts", store.arena.free() as u32, all as u32);
}

/// Writes over all that is free.
fn spoil(arena: &Arena) {
    let left = Layout::from_size_align(arena.free(), ALIGN).ok().and_then(|all| arena.block(all));
    if let Some(mut left) = left {
        left.bytes().fill(0xA5);
    }
}

/// What the memory of a part has before anybody used it. It is the only one in the arena.
async fn just_loaded(arena: &'static Arena, what: &'static str) -> [u8; 32] {
    let part = load(arena, what, &mut Stored::new(what)).await;
    defmt::unwrap!(part.ok().map(drop), "{} is refused", what);
    let room = defmt::unwrap!(made::MANIFEST.find(what).map(oxiflipper_modules::Listed::room));
    // The first gap is where it was.
    let place = Layout::from_size_align(room, ALIGN).ok().and_then(|room| arena.block(room));
    sha256(&[defmt::unwrap!(place).bytes()])
}

async fn load(arena: &'static Arena, what: &'static str, file: &mut Stored) -> Result<Loaded, Refusal<Error>> {
    let part = made::MANIFEST.find(what).ok_or(Refusal::Unknown)?;
    let mut block = arena.block_for(part).ok_or(Refusal::NoRoom)?;
    let (bytes, base) = <&Arena as Ground>::bytes(&mut block);
    errand(|here| read(&made::MANIFEST, part, &mut Paced(here, file), bytes, base)).await?;
    Ok(arena.begin(part, block))
}

/// A file that is there at once, however much of it is asked for, and may be damaged.
pub struct Stored {
    file: &'static [u8],
    at: usize,
    /// It ends here. It may be after the end of the right file.
    end: usize,
    /// This byte has another value.
    wrong: Option<usize>,
}

impl Stored {
    pub fn new(what: &str) -> Self {
        let file = FILES.iter().find(|(name, _)| *name == what).map_or(&[][..], |(_, file)| file);
        Self { file, at: 0, end: file.len(), wrong: None }
    }
}

impl Source for Stored {
    type Error = Error;

    fn read(&mut self, into: &mut [u8], beside: Beside<'_>) -> Result<usize, Error> {
        while beside() {}
        let count = into.len().min(self.end - self.at);
        let (there, after) = into[..count].split_at_mut(count.min(self.file.len().saturating_sub(self.at)));
        there.copy_from_slice(&self.file[self.at..][..there.len()]);
        after.fill(0);
        if let Some(wrong) = self.wrong.and_then(|wrong| wrong.checked_sub(self.at)).filter(|wrong| *wrong < count) {
            into[wrong] ^= 1;
        }
        self.at += count;
        Ok(count)
    }
}

/// The same, and the others have a turn as often as with a card.
struct Paced<'s>(Stand<'s>, &'s mut Stored);

impl Source for Paced<'_> {
    type Error = Error;

    fn read(&mut self, into: &mut [u8], beside: Beside<'_>) -> Result<usize, Error> {
        self.0.wait_beside(ready(()), beside).map_err(|_| Error::Gone)?;
        self.1.read(into, &mut || false)
    }
}

/// What a person would be told, or 0 when it is good.
async fn refusal(arena: &'static Arena, what: &'static str, mut file: Stored) -> u32 {
    match load(arena, what, &mut file).await {
        Ok(_) => 0,
        Err(Refusal::Unknown) => 1,
        Err(Refusal::NoRoom) => 2,
        Err(Refusal::OtherBuild(version)) => version.into_iter().fold(3, |all, part| all * 100 + u32::from(part)),
        Err(Refusal::Cut) => 4,
        Err(Refusal::Changed) => 5,
        Err(Refusal::Unread(_)) => 6,
    }
}

async fn refuse(arena: &'static Arena, found: &mut Findings) {
    /// Where the header has the number of the build.
    const BUILD: usize = 8;

    let what = defmt::unwrap!(opened().next());
    let file = || Stored::new(what);
    let length = file().file.len();
    found.check("a part that this build does not have", refusal(arena, "nowhere.mod", file()).await, 1);
    let mut longest = Duration::MIN;
    for what in opened() {
        let mut code = u32::MAX;
        longest = longest.max(longest_wait(async { code = refusal(arena, what, Stored::new(what)).await }).await);
        found.check(what, code, 0);
    }
    found.is("while a part loads, all else waits for 1 ms at most", longest <= Duration::from_millis(1));
    let stop = async {
        for _ in 0..20 {
            yield_now().await;
        }
    };
    let stopped = select(refusal(arena, what, file()), stop).await;
    found.is("loading stops halfway", matches!(stopped, Either::Second(())));
    let version = env!("CARGO_PKG_VERSION").split('.').filter_map(|part| part.parse().ok());
    let version = version.fold(3, |all, part: u32| all * 100 + part);
    let other = Stored { wrong: Some(BUILD), ..file() };
    found.check("another build, with its version", refusal(arena, what, other).await, version);
    found.check("one byte more", refusal(arena, what, Stored { end: length + 1, ..file() }).await, 5);

    let places = || (0..length).step_by(length / 41).chain([length - 1]);
    let is_build = |at: &usize| (BUILD..BUILD + 16).contains(at);
    let (mut cut, mut changed) = (0, 0);
    for at in places() {
        cut += u32::from(refusal(arena, what, Stored { end: at, ..file() }).await == 4);
        changed += u32::from(refusal(arena, what, Stored { wrong: Some(at), ..file() }).await == 5);
    }
    defmt::assert!(!places().any(|at| is_build(&at)));
    let count = places().count() as u32;
    found.check("files that end too early", cut, count);
    found.check("files with one byte changed", changed, count);
}

/// For how long this keeps everything else from its turn, at the longest.
async fn longest_wait(work: impl Future) -> Duration {
    let (mut longest, mut last) = (Duration::MIN, Instant::now());
    select(work, async {
        loop {
            yield_now().await;
            longest = longest.max(last.elapsed());
            last = Instant::now();
        }
    })
    .await;
    longest.max(last.elapsed())
}
