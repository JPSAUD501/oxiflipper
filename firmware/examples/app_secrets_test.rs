// SPDX-License-Identifier: GPL-3.0-only

//! Puts the keys of the apps on trial: a package from the card locks a file, another one with the same folder wants to read
//! it, the device starts again, and the person deletes everything. scripts/app-secrets-test/run.py makes the card and the
//! key in the chip, runs this three times in the emulator with the flash kept, and says if it held.
//!
//! It must not run on a device that somebody uses: it erases what the device keeps on itself.

#![no_std]
#![no_main]
// The parts of the firmware that this does not need.
#![allow(dead_code, unused_macros, unfulfilled_lint_expectations)]

use core::cell::RefCell;

use cortex_m::peripheral::SCB;
use defmt_rtt as _;
use embassy_executor::{InterruptExecutor, Spawner};
use embassy_stm32::{Peri, interrupt, interrupt::InterruptExt, peripherals::IPCC};
use embassy_time::{Duration, Instant, Timer};
use oxiflipper_calls::{Event, LONGEST_CARD};
use oxiflipper_design::{Content, Turn};
use oxiflipper_kit::{
    self as kit, Battery, Block, Clock, Crypt, DateTime, Deed, Glow, Hours, Language, LogLevel, Naming, NoKey,
    NoRandom, Note, Order, Rgb, Rights, Sound, Units, bluetooth::Name,
};
use oxiflipper_modules::Bytes;
use oxiflipper_ports::{Card, Files, Folder, KeyDesk, Keys, Pool};
use oxiflipper_sandbox::{Allowed, Checked, Guest, Home, Now, Package, Screen, Slots, Window, load};
use oxiflipper_storage::{Error, File};
use oxiflipper_ui::Erased;

#[path = "../src/arena.rs"]
mod arena;
#[path = "../src/bench.rs"]
mod bench;
#[path = "../src/beside.rs"]
mod beside;
#[path = "../src/bluetooth.rs"]
mod bluetooth;
#[path = "../src/board.rs"]
mod board;
#[path = "../src/bus.rs"]
mod bus;
#[path = "../src/cage.rs"]
mod cage;
#[path = "../src/calendar.rs"]
mod calendar;
#[path = "../src/card.rs"]
mod card;
#[path = "../src/clock.rs"]
mod clock;
#[path = "../src/crash.rs"]
mod crash;
#[path = "../src/display.rs"]
mod display;
#[path = "../src/errand.rs"]
mod errand;
#[path = "../src/feedback.rs"]
mod feedback;
#[path = "../src/flash.rs"]
mod flash;
#[path = "../src/header/mod.rs"]
mod header;
#[path = "../src/held.rs"]
mod held;
#[path = "../src/interrupts.rs"]
mod interrupts;
#[path = "../src/keys.rs"]
mod keys;
#[path = "../src/light.rs"]
mod light;
#[path = "../src/log.rs"]
mod log;
#[path = "../src/platform"]
mod platform {
    pub mod card;
}
#[path = "../src/ports"]
mod ports {
    pub mod app_secrets;
    pub mod cipher;
    pub mod clock;
    pub mod files;
    pub mod random;
    pub mod store;
}
#[path = "../src/placed.rs"]
mod placed;
#[path = "../src/random.rs"]
mod random;
#[path = "trial/report.rs"]
mod report;
#[path = "../src/restart.rs"]
mod restart;
#[path = "../src/second_core.rs"]
mod second_core;
#[path = "../src/secrets.rs"]
mod secrets;
#[path = "../src/semaphore.rs"]
mod semaphore;
#[path = "../src/shared.rs"]
mod shared;
#[path = "../src/sleep.rs"]
mod sleep;
#[path = "../src/speaker.rs"]
mod speaker;
#[path = "../src/stand.rs"]
mod stand;
#[path = "../src/strip.rs"]
mod strip;
#[path = "../src/time.rs"]
mod time;
#[path = "../src/turns.rs"]
mod turns;
#[path = "../src/urgent.rs"]
mod urgent;
#[path = "../src/usb.rs"]
mod usb;
#[path = "../src/watch.rs"]
mod watch;

use arena::Arena;
use beside::beyond;
use board::Board;
use cage::{Cage, Seat};
use ports::{app_secrets::AppSecrets, files::OwnDesk, store::Store};
use report::Findings;
use second_core::Mailbox;
use shared::Shared;

static EXECUTOR: InterruptExecutor = InterruptExecutor::new();

#[interrupt]
fn LCD() {
    // SAFETY: only this interrupt calls it, and it is masked until `start`.
    unsafe { EXECUTOR.on_interrupt() }
}

#[cortex_m_rt::entry]
fn main() -> ! {
    let mut core = start();
    loop {
        cage::run_next();
        sleep::rest(&mut core, cage::is_wanted);
    }
}

struct Parts {
    shared: &'static Shared,
    card: board::Card,
    mailbox: Peri<'static, IPCC>,
    seat: Seat,
}

/// What this takes of the stack is free again after it, as in the firmware.
#[inline(never)]
fn start() -> SCB {
    let (parts, core) = take_apart();
    interrupt::LCD.set_priority(interrupts::TASKS);
    EXECUTOR.start(interrupt::LCD).spawn(defmt::unwrap!(begin(parts)));
    core
}

/// No task may run over this, because the parts of the chip are on the stack.
#[inline(never)]
fn take_apart() -> (Parts, SCB) {
    let Board { shared, card, mailbox, services, mut memory_protection, .. } = Board::take();
    let mut core = services.core;
    crash::protect(&mut memory_protection);
    crash::look_back();
    let seat = cage::start(&mut core, memory_protection);
    calendar::start(services.clock, services.saved);
    let shared = defmt::unwrap!(cortex_m::singleton!(: Shared = shared));
    (Parts { shared, card, mailbox, seat }, core)
}

/// Apart, because it is on the stack for a moment too.
#[inline(never)]
fn card_keeper(card: board::Card, shared: &'static Shared, arena: &'static Arena) -> &'static card::Keeper {
    defmt::unwrap!(beyond!(card::Keeper, arena)).write(card::keeper(card.detect, shared))
}

/// Apart from the first task, as in the firmware.
#[inline(never)]
fn store(shared: &'static Shared, arena: &'static Arena) -> &'static Store {
    defmt::unwrap!(beyond!(Store, arena)).write(Store::new(&shared.flash, &shared.second_core))
}

/// The first task, which starts the others: what they share is only made for one executor.
#[embassy_executor::task]
async fn begin(parts: Parts) {
    // SAFETY: this is a task, so who asks is its executor.
    let tasks = unsafe { Spawner::for_current_executor() }.await;
    let Parts { shared, card, mailbox, seat } = parts;
    let arena: &Arena = defmt::unwrap!(cortex_m::singleton!(: Arena = defmt::unwrap!(Arena::take())));
    let keeper = card_keeper(card, shared, arena);
    let store = store(shared, arena);
    let pool: &Pool = defmt::unwrap!(cortex_m::singleton!(: Pool = Pool::new()));
    let desk: &KeyDesk = defmt::unwrap!(cortex_m::singleton!(: KeyDesk = KeyDesk::new()));
    let secrets: &AppSecrets = defmt::unwrap!(cortex_m::singleton!(: AppSecrets = AppSecrets::new(store, pool)));
    tasks.spawn(defmt::unwrap!(card::run(keeper)));
    tasks.spawn(defmt::unwrap!(ports::store::run(store)));
    tasks.spawn(defmt::unwrap!(ports::random::run(pool, &shared.random)));
    tasks.spawn(defmt::unwrap!(ports::cipher::run(desk, &shared.secrets, &shared.second_core)));
    tasks.spawn(defmt::unwrap!(ports::app_secrets::run(secrets)));
    let desks = platform::card::start(tasks, keeper, &ports::clock::Ticking);
    let device = Device { store, secrets, keys: Keys::new(desk), mailbox: Mailbox::new(mailbox, &shared.second_core) };
    tasks.spawn(defmt::unwrap!(judge(device, arena, desks.front, desks.guest, seat)));
}

struct Device {
    store: &'static Store,
    secrets: &'static AppSecrets,
    keys: Keys<'static>,
    mailbox: Mailbox,
}

const LOCKER: &str = "locker.oxi";
/// The same app from somebody else: its name, its id and its folder are the same, and its file is not.
const OTHER: &str = "other.oxi";
const LONG: Duration = Duration::from_secs(30);

#[embassy_executor::task]
async fn judge(device: Device, arena: &'static Arena, packages: OwnDesk, home: OwnDesk, seat: Seat) {
    let mut found = Findings;
    let Device { store, secrets, keys, mut mailbox } = device;
    let is_there_at_once = secrets.list_key().is_ok();
    found.is("the second core starts", mailbox.start().await.is_ok());

    let screen = defmt::unwrap!(cortex_m::singleton!(: Screen = const { Screen::new() }));
    let (packages, home, seat) = (RefCell::new(packages), RefCell::new(home), RefCell::new(seat));
    let place = Place { secrets, keys, arena, screen, packages: &packages, home: &home, seat: &seat };
    let Some(locker) = place.allow(LOCKER, None).await else { return found.is("the card has the packages", false) };
    let Some(other) = place.allow(OTHER, None).await else { return found.is("the card has the packages", false) };
    let is_first = !place.has_locked().await;

    if is_first {
        found.is("a device that is new has no secret yet", !is_there_at_once);
        found.is("it has one soon", is_soon(secrets).await);
        found.is("an app locks a file", place.says(LOCKER, &locker, "/lock", "locked").await);
        found.is("and opens it", place.says(LOCKER, &locker, "/open", "opened").await);
        found.is(
            "another app with its folder gets another key",
            place.says(OTHER, &other, "/open", "another key").await,
        );
        let newer = defmt::unwrap!(place.allow(OTHER, Some(&locker)).await);
        found.is("a newer version of it gets the same one", place.says(OTHER, &newer, "/open", "opened").await);
        found.is("a key in the chip opens an old file", place.says(LOCKER, &locker, "/slot 12", "opened").await);
        found.is("no app gets to the others", place.says(LOCKER, &locker, "/other slots", "refused").await);
        return found.end();
    }

    if is_there_at_once {
        found.is("the app opens its file after a restart", place.says(LOCKER, &locker, "/open", "opened").await);
        found.is("and the other one does not", place.says(OTHER, &other, "/open", "another key").await);
        found.is("everything is deleted", store.reset(Erased::Settings, LONG).await);
        found.is("no app has a key after that", place.says(LOCKER, &locker, "/open", "no key").await);
        return found.end();
    }

    found.is("there is a new secret after another restart", is_soon(secrets).await);
    found.is("the app hears of another key", place.says(LOCKER, &locker, "/open", "another key").await);
    found.is("it locks the file again", place.says(LOCKER, &locker, "/lock", "locked").await);
    found.is("and opens that", place.says(LOCKER, &locker, "/open", "opened").await);
    found.end();
}

/// Whether there is a secret within five seconds.
async fn is_soon(secrets: &AppSecrets) -> bool {
    let start = Instant::now();
    while secrets.list_key().is_err() && start.elapsed() < Duration::from_secs(5) {
        Timer::after_millis(20).await;
    }
    secrets.list_key().is_ok()
}

/// Where an app is opened.
struct Place<'p> {
    secrets: &'static AppSecrets,
    keys: Keys<'static>,
    arena: &'p Arena,
    screen: &'p Screen,
    packages: &'p RefCell<OwnDesk>,
    home: &'p RefCell<OwnDesk>,
    seat: &'p RefCell<Seat>,
}

#[expect(clippy::await_holding_refcell_ref, reason = "one app is open at a time, and nothing else asks for them")]
impl Place<'_> {
    /// As if the person said yes to it.
    async fn allow(&self, file: &str, before: Option<&Allowed>) -> Option<Allowed> {
        let mut desk = self.packages.borrow_mut();
        let mut room = [0; LONGEST_CARD];
        let checked = Checked::new(&mut OnCard::open(desk.card(), file).await.ok()?, &mut room).await.ok()?;
        Some(checked.allow(Rights::NONE, before))
    }

    async fn has_locked(&self) -> bool {
        const HOME: Folder = Folder::new("apps_data/locker");
        let mut desk = self.packages.borrow_mut();
        let Ok(path) = HOME.path("locked") else { return false };
        Files::new(desk.card()).stat(path).await.is_ok()
    }

    /// Opens the app with this deed, and looks whether its screen says that.
    async fn says(&self, file: &str, allowed: &Allowed, deed: &str, wanted: &str) -> bool {
        let (mut packages, mut home, mut seat) =
            (self.packages.borrow_mut(), self.home.borrow_mut(), self.seat.borrow_mut());
        let mut room = [0; LONGEST_CARD];
        let Ok(mut package) = OnCard::open(packages.card(), file).await else { return false };
        let Ok(looked) = Package::look(&mut package, &mut room).await else { return false };
        let home = Home::new(Files::new(home.card()), looked.card.folder, allowed.rights(), None);
        let (Some(home), Some(mut block)) = (home, self.arena.block(looked.memory())) else { return false };
        let base = block.start().addr().get() as u32;
        package.at = 0;
        let Ok(placed) = load(&mut package, allowed, block.bytes(), base).await else { return false };
        let Some(cage) = Cage::new(&mut seat, block, &placed) else { return false };
        let device = Mine { secrets: self.secrets, keys: self.keys, app: *allowed };
        let window = Window::shut();
        let mut guest = Guest::new(cage, home, Mute, device, self.screen, &window);
        if guest.tell(Event::Open { file: Some(deed), random: 0 }, now(), |_| ()).await.is_err() {
            return false;
        }
        let mut is_said = false;
        self.screen.show(&mut |view| {
            is_said = matches!(&view.content, Content::Message(message) if message.heading == wanted);
        });
        is_said
    }
}

fn now() -> Now {
    const CLOCK: Clock =
        Clock { time: DateTime::from_seconds(0), millisecond: 0, hours: Hours::Day, order: Order::DayMonthYear };
    Now {
        time: Instant::now().as_millis() as u32,
        language: Language::English,
        units: Units::Metric,
        name: Name::new("Flipper"),
        naming: Naming::default(),
        turn: Turn::Landscape,
        clock: CLOCK,
        battery: Battery::default(),
    }
}

/// The file of a package on the card, from its start on.
struct OnCard<'c> {
    files: Files<'c>,
    file: File,
    at: u64,
}

impl<'c> OnCard<'c> {
    async fn open(card: &'c dyn Card, name: &str) -> Result<Self, Error> {
        const APPS: Folder = Folder::new("apps");
        let mut files = Files::new(card);
        let file = files.open(APPS.path(name)?).await?;
        Ok(Self { files, file, at: 0 })
    }
}

impl Bytes for OnCard<'_> {
    type Error = Error;

    async fn read(&mut self, into: &mut [u8]) -> Result<usize, Error> {
        let count = self.files.read(&mut self.file, self.at, into).await?;
        self.at += count as u64;
        Ok(count)
    }
}

/// What the app that is open gets of the device. It is only about keys here.
struct Mine {
    secrets: &'static AppSecrets,
    keys: Keys<'static>,
    app: Allowed,
}

impl kit::Device for Mine {
    fn light(&mut self, _: Option<Glow>) {}

    fn blink(&mut self, _: Rgb, _: u16) {}

    fn vibrate(&mut self, _: &[u16]) -> usize {
        0
    }

    fn backlight(&mut self, _: Option<u8>) {}

    fn random_bytes(&mut self, _: &mut [u8]) -> Result<(), NoRandom> {
        Err(NoRandom)
    }

    fn did(&mut self, _: Deed) {}

    fn log_level(&mut self) -> Option<LogLevel> {
        None
    }

    fn log(&mut self, _: LogLevel, _: &str) {}

    fn micros(&mut self) -> u32 {
        Instant::now().as_micros() as u32
    }

    fn own_key(&mut self) -> Result<[u8; 32], NoKey> {
        self.secrets.own_key(&self.app)
    }
}

impl Slots for Mine {
    async fn work(&mut self, slot: u8, crypt: Crypt, start: &Block, blocks: &mut [Block]) -> Result<(), NoKey> {
        self.keys.work(slot, crypt, start, blocks).await
    }
}

struct Mute;

impl Sound for Mute {
    fn play(&mut self, _: &[Note]) -> usize {
        0
    }

    fn add(&mut self, _: &[Note]) -> usize {
        0
    }

    fn stream(&mut self, _: u32) -> bool {
        false
    }

    fn stop(&mut self) {}
}
