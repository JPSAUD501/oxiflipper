// SPDX-License-Identifier: GPL-3.0-only

//! The settings that a card brings, with the card, the store and the tasks of the firmware, and a shell that nobody sees.
//! scripts/settings-test/run.py runs it in the emulator with a card that comes from Momentum, changes the card, starts the
//! device again, and says if the settings are what they should be. From time to time somebody asks for one, as a program does.
//!
//! It keeps settings in the flash and renames files, so it must not run on a device that somebody needs.

#![no_std]
#![no_main]

use core::sync::atomic::{AtomicU8, AtomicU32, Ordering::Relaxed};

use cortex_m::asm;
use defmt_rtt as _;
use embassy_executor::{InterruptExecutor, Spawner};
use embassy_futures::select::select;
use embassy_stm32::{interrupt, interrupt::InterruptExt};
use embassy_time::{Duration, Instant, Ticker};
use oxiflipper_area_settings::{Answer, Answers, Ringer, UNREADABLE};
use oxiflipper_cc1101::{Place, Range, Rules};
use oxiflipper_choices::{Choices, NAME};
use oxiflipper_design::{Content, Name, Text, Touch, View};
use oxiflipper_parts::identity;
use oxiflipper_ports::{Limits, Store as _};
use oxiflipper_protocol::oxi::{ProblemCode, Reply, Request, SettingsGet};
use oxiflipper_ui::{
    App, AtHome, Both, Change, Device, Favorites, Groups, Nature, NoWork, Settings, Shell, Shown, groups, options,
};
use panic_probe as _;

#[path = "../src/arena.rs"]
mod arena;
#[path = "../src/bench.rs"]
mod bench;
#[path = "../src/beside.rs"]
mod beside;
#[path = "../src/bluetooth.rs"]
#[allow(dead_code, reason = "it has no job here")]
mod bluetooth;
#[allow(dead_code, reason = "this needs only some of it")]
#[path = "../src/board.rs"]
mod board;
#[path = "../src/bus.rs"]
mod bus;
#[path = "../src/calendar.rs"]
#[allow(dead_code, reason = "this needs only some of it")]
mod calendar;
#[path = "../src/card.rs"]
mod card;
#[path = "../src/clock.rs"]
mod clock;
#[path = "../src/display.rs"]
#[allow(dead_code, reason = "it has no job here")]
mod display;
#[path = "../src/feedback.rs"]
#[allow(dead_code, reason = "this needs only some of it")]
mod feedback;
#[path = "../src/flash.rs"]
#[allow(dead_code, reason = "it has no job here")]
mod flash;
#[path = "../src/from_card.rs"]
mod from_card;
#[path = "../src/gauge.rs"]
mod gauge;
#[path = "../src/header/mod.rs"]
mod header;
#[path = "../src/held.rs"]
#[allow(dead_code, reason = "this needs only some of it")]
mod held;
#[path = "../src/interrupts.rs"]
mod interrupts;
#[path = "../src/kept.rs"]
#[allow(dead_code, reason = "this needs only some of it")]
mod kept;
#[path = "../src/keys.rs"]
#[allow(dead_code, reason = "it has no job here")]
mod keys;
#[allow(dead_code, reason = "this needs only some of it")]
#[path = "../src/light.rs"]
mod light;
#[path = "../src/loader.rs"]
#[allow(dead_code, reason = "this needs only some of it")]
mod loader;
#[path = "../src/log.rs"]
#[allow(dead_code, reason = "this needs only some of it")]
mod log;
#[path = "../src/platform"]
mod platform {
    pub mod answers;
    pub mod card;
    #[allow(dead_code, reason = "nothing is sent here")]
    pub mod region;
    pub mod settings;
    #[allow(dead_code, reason = "no shell asks for it here")]
    pub mod trash;
}
#[path = "../src/ports"]
#[allow(dead_code, reason = "this needs only some of it")]
mod ports {
    pub mod clock;
    pub mod files;
    pub mod store;
}
#[path = "../src/piece.rs"]
mod piece;
#[path = "../src/placed.rs"]
mod placed;
#[path = "../src/power.rs"]
#[allow(dead_code, reason = "this needs only some of it")]
mod power;
#[path = "../src/random.rs"]
#[allow(dead_code, reason = "it has no job here")]
mod random;
#[path = "../src/restart.rs"]
#[allow(dead_code, reason = "this needs only some of it")]
mod restart;
#[path = "../src/second_core.rs"]
#[allow(dead_code, reason = "it has no job here")]
mod second_core;
#[path = "../src/secrets.rs"]
#[allow(dead_code, reason = "it has no job here")]
mod secrets;
#[path = "../src/semaphore.rs"]
mod semaphore;
#[path = "../src/shared.rs"]
#[allow(dead_code, reason = "this needs only some of it")]
mod shared;
#[path = "../src/sleep.rs"]
#[allow(dead_code, reason = "this needs only some of it")]
mod sleep;
#[path = "../src/speaker.rs"]
#[allow(dead_code, reason = "this needs only some of it")]
mod speaker;
#[path = "../src/strip.rs"]
#[allow(dead_code, reason = "this needs only some of it")]
mod strip;
#[path = "../src/time.rs"]
mod time;
#[path = "../src/turns.rs"]
mod turns;
#[path = "../src/urgent.rs"]
#[expect(dead_code, reason = "no radio is a card here")]
mod urgent;
#[path = "../src/usb.rs"]
#[allow(dead_code, reason = "this needs only some of it")]
mod usb;
#[path = "../src/watch.rs"]
#[allow(dead_code, reason = "this needs only some of it")]
mod watch;

use arena::Arena;
use beside::{beside, beyond};
use board::Board;
use platform::{
    answers::{self, Counter, News},
    region::Country,
};
use ports::store::{Store, table::SETTINGS};
use shared::Shared;

const MOST: usize = SETTINGS.key.limit();

mod areas {
    pub type App = super::Areas;
}

/// How long after an answer the next question comes, which is longer than the code for it stays.
const ASKS_AGAIN: Duration = Duration::from_secs(6);

/// What run.py finds in the memory, by its mark. The order is the one there.
#[repr(C)]
struct Report {
    mark: [u8; 16],
    /// Since the start, by the clock of the firmware.
    millis: AtomicU32,
    /// The letters of the country that counts, and 0 for a device that nobody told where it is.
    country: AtomicU32,
    /// 1 when the person goes beyond the region, and 2 more when they go beyond the usual ranges.
    switches: AtomicU32,
    /// How often the shell could not keep something.
    unkept: AtomicU32,
    /// How often a program got the setting that it asked for, and how often it heard that the code is not there.
    answers: AtomicU32,
    refusals: AtomicU32,
    /// The settings as the store has them, as they count now.
    length: AtomicU32,
    kept: [AtomicU8; MOST],
}

static REPORT: Report = Report {
    mark: *b"oxi settings 3\0\0",
    millis: AtomicU32::new(0),
    country: AtomicU32::new(0),
    switches: AtomicU32::new(0),
    unkept: AtomicU32::new(0),
    answers: AtomicU32::new(0),
    refusals: AtomicU32::new(0),
    length: AtomicU32::new(0),
    kept: [const { AtomicU8::new(0) }; MOST],
};

static EXECUTOR: InterruptExecutor = InterruptExecutor::new();

#[interrupt]
fn LCD() {
    // SAFETY: only this interrupt calls it, and it is masked until `start`.
    unsafe { EXECUTOR.on_interrupt() }
}

options! {
    /// That of the area of the computer, whose file both firmwares write.
    struct Remote {
        name: Text<19> = Text::EMPTY => Both("", ""),
    }
}

options! {
    /// Those of the area of Sub-GHz. There only the person may change them, and here nobody is there to say yes.
    struct Radio {
        beyond: bool = false => Both("", ""),
        wider: bool = false => Both("", ""),
    }
}

#[derive(Default)]
struct Areas {
    computer: Remote,
    subghz: Radio,
}

groups! { Areas { computer subghz } }

impl App for Areas {
    type Work = NoWork;
    type Found = NoWork;
    type Picture = &'static mut oxiflipper_ui::LentPicture;
    type Home = &'static mut AtHome;

    fn at_home(&mut self) -> Self::Home {
        defmt::unwrap!(cortex_m::singleton!(: AtHome = AtHome::default()))
    }

    fn nature(&self) -> Nature {
        Nature::STILL
    }

    fn show(&self, to: &mut Shown<'_>, _: &Settings, _: &Favorites) {
        to.view("test", &View::new(Name("Test"), Content::Loading("")));
    }

    fn touch(&mut self, _: Touch, _: bool, _: &mut Device<'_>) -> Change {
        Change::Stay
    }

    fn end(&mut self, _: &mut Device<'_>) -> Change {
        Change::Stay
    }

    fn stop(&mut self, _: &mut Device<'_>) -> Change {
        Change::Stay
    }

    fn home(&mut self, _: &mut Device<'_>) {}

    fn work(&self) -> Option<NoWork> {
        None
    }

    fn options(&self) -> &dyn Groups {
        self
    }

    fn options_mut(&mut self) -> Option<&mut dyn Groups> {
        Some(self)
    }
}

#[cortex_m_rt::entry]
fn main() -> ! {
    start();
    loop {
        asm::wfi();
    }
}

struct Parts {
    shared: &'static Shared,
    card: board::Card,
    region: Option<identity::Region>,
}

/// What this takes of the stack is free again after it, as in the firmware.
#[inline(never)]
fn start() {
    let board = Board::take();
    calendar::start(board.services.clock, board.services.saved);
    let shared: &Shared = defmt::unwrap!(cortex_m::singleton!(: Shared = board.shared));
    interrupt::LCD.set_priority(interrupts::TASKS);
    EXECUTOR.start(interrupt::LCD).spawn(defmt::unwrap!(begin(Parts {
        shared,
        card: board.card,
        region: board.identity.region
    })));
}

/// Apart from the first task, as in the firmware.
#[inline(never)]
fn card_keeper(card: board::Card, shared: &'static Shared) -> &'static card::Keeper {
    defmt::unwrap!(cortex_m::singleton!(: card::Keeper = card::keeper(card.detect, shared)))
}

#[inline(never)]
fn store(shared: &'static Shared, arena: &'static Arena) -> &'static Store {
    defmt::unwrap!(beyond!(Store, arena)).write(Store::new(&shared.flash, &shared.second_core))
}

/// The first task, which starts the others: what they share is only made for one executor.
#[embassy_executor::task]
async fn begin(parts: Parts) {
    // SAFETY: this is a task, so who asks is its executor.
    let tasks = unsafe { Spawner::for_current_executor() }.await;
    let Parts { shared, card, region } = parts;
    let keeper = card_keeper(card, shared);
    tasks.spawn(defmt::unwrap!(light::run(&shared.bus, &shared.motor)));
    tasks.spawn(defmt::unwrap!(power::run(&shared.bus)));
    tasks.spawn(defmt::unwrap!(card::run(keeper)));
    let arena: &Arena = defmt::unwrap!(cortex_m::singleton!(: Arena = defmt::unwrap!(Arena::take())));
    let store = store(shared, arena);
    tasks.spawn(defmt::unwrap!(ports::store::run(store)));
    let desks = platform::card::start(tasks, keeper, &ports::clock::Ticking);

    let shell = shell(store, arena);
    let country: &Country = defmt::unwrap!(cortex_m::singleton!(: Country = Country::new(region)));
    let choices: &Choices = defmt::unwrap!(cortex_m::singleton!(: Choices = Choices::new(store)));
    platform::settings::start(tasks, keeper, desks.settings, choices, country, arena);
    let counter: &Counter = defmt::unwrap!(cortex_m::singleton!(: Counter = Counter::new()));
    let news: &News = defmt::unwrap!(cortex_m::singleton!(: News = News::new()));
    tasks.spawn(defmt::unwrap!(answers::run(counter, news, arena, keeper)));
    tasks.spawn(defmt::unwrap!(run(shell, choices, store, country, counter)));
}

#[inline(never)]
#[expect(clippy::mut_from_ref, reason = "it is in a place of its own")]
fn shell(store: &Store, arena: &'static Arena) -> &'static mut Shell<Areas> {
    let shell = Shell::new_in(defmt::unwrap!(beside!(Shell<Areas>, arena)), Areas::default, Settings::default());
    Choices::bring_back(shell, store);
    shell.start_up(0);
    shell
}

fn switches(rules: &Rules<'_>) -> u32 {
    u32::from(rules.place == Place::Ignored) + 2 * u32::from(rules.range == Range::Extended)
}

/// Asks as a program does, and is wrong when the answer is another one than the shell has.
fn ask(answer: Answer<Areas>, shell: &mut Shell<Areas>, ringer: &mut Ringer) -> Result<(), ProblemCode> {
    const KEY: &str = "display.light";
    let request = Request::SettingsGet(SettingsGet { key: KEY });
    let (mut said, mut is) = (Text::<8>::EMPTY, Text::<8>::EMPTY);
    answer((shell, ringer), &request, calendar::now(), &mut |reply| {
        if let Reply::SettingsGet(found) = reply
            && !found.english.is_empty()
        {
            said = Text::of(found.value);
        }
    })?;
    shell.find_setting(KEY, &mut |setting| is = Text::of(setting.now));
    if said == is { Ok(()) } else { Err(ProblemCode::Failed) }
}

/// As the task of the interface does it.
#[embassy_executor::task]
async fn run(
    shell: &'static mut Shell<Areas>,
    choices: &'static Choices,
    store: &'static Store,
    country: &'static Country,
    counter: &'static Counter,
) {
    let mut ticker = Ticker::every(Duration::from_millis(50));
    let answers = Answers::FromCard(counter);
    let (mut ringer, mut asks_at) = (Ringer::new(&UNREADABLE), Instant::MIN);
    loop {
        if shell.is_locked() {
            ticker.next().await;
        } else {
            select(ticker.next(), choices.waits()).await;
        }
        if Instant::now() >= asks_at
            && let Some(code) = answers.code()
        {
            let count = if code.and_then(|answer| ask(answer, shell, &mut ringer)).is_ok() {
                &REPORT.answers
            } else {
                &REPORT.refusals
            };
            count.fetch_add(1, Relaxed);
            asks_at = Instant::now() + ASKS_AGAIN;
        }
        let now = Instant::now().as_millis() as u32;
        shell.tick(now);
        shell.picture();
        if choices.turn(shell, store, None).is_err() {
            REPORT.unkept.fetch_add(1, Relaxed);
        }
        country.follow(shell);
        let law = country.law();
        let letters = law.region().map_or(0, |region| u16::from_be_bytes(region.country).into());
        REPORT.country.store(letters, Relaxed);
        REPORT.switches.store(law.with(Limits::Wider, switches), Relaxed);
        let mut length = 0;
        store.show(NAME, &mut |part| {
            REPORT.kept[length..].iter().zip(part).for_each(|(place, byte)| place.store(*byte, Relaxed));
            length += part.len();
        });
        REPORT.length.store(length as u32, Relaxed);
        REPORT.millis.store(now, Relaxed);
    }
}
