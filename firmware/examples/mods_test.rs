// SPDX-License-Identifier: GPL-3.0-only

//! Opens apps from the card as the device does: found in the list, allowed, inside the real shell and on the display, with
//! the light, the motor and the speaker. One of them is firmware/apps/examples/hostile.rs, which does what a file in its
//! folder says. scripts/mods-test/run.py makes the card and runs this in the emulator.

#![no_std]
#![no_main]
#![allow(dead_code, unfulfilled_lint_expectations, reason = "it takes the files of the firmware, and not all in them")]

use core::{
    cell::Cell,
    ops::ControlFlow,
    sync::atomic::{AtomicU32, Ordering::Relaxed},
    task::{Context, Poll},
};

use cortex_m::peripheral::SCB;
use defmt_rtt as _;
use embassy_executor::{InterruptExecutor, Spawner};
use embassy_futures::{join::join, select::select};
use embassy_stm32::{interrupt, interrupt::InterruptExt, pac};
use embassy_time::{Duration, Instant, Timer};
use oxiflipper_catalog::System;
use oxiflipper_design::{Fact, HOLD, Key as Button, Text, Turn};
use oxiflipper_kit::{Battery, Hours, Language, Modules, Naming, Order, Units, bluetooth::Name};
use oxiflipper_nfc::Protocol;
use oxiflipper_parts::{
    engine::{self, Program},
    identity::{Panel, Serial},
    light::ADDRESS,
};
use oxiflipper_ports::{
    Clock, Files, KeyDesk, Keys, Path, Pool,
    mods::{Among, Key, Kin, Mods, Next, Refusal, Trouble},
};
use oxiflipper_sandbox::{Beside, Door as _, Game, catch_up};
use oxiflipper_storage::Stamp;
use oxiflipper_ui::{App as _, Settings, Shell, settings::LockAfter};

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
#[path = "../src/gauge.rs"]
mod gauge;
#[path = "../src/header/mod.rs"]
mod header;
#[path = "../src/held.rs"]
mod held;
#[path = "../src/interrupts.rs"]
mod interrupts;
#[path = "../src/kept.rs"]
mod kept;
#[path = "../src/keys.rs"]
mod keys;
#[path = "../src/light.rs"]
mod light;
#[path = "../src/loader.rs"]
mod loader;
#[path = "../src/log.rs"]
mod log;
#[path = "../src/placed.rs"]
mod placed;
#[path = "../src/platform"]
mod platform {
    pub mod app;
    pub mod card;
    pub mod seldom;
}
#[path = "../src/ports"]
mod ports {
    pub mod app_secrets;
    pub mod clock;
    pub mod files;
    pub mod mods;
    pub mod store;
}
#[path = "../src/power.rs"]
mod power;
#[path = "../src/random.rs"]
mod random;
#[path = "trial/report.rs"]
mod report;
#[path = "../src/restart.rs"]
mod restart;
#[path = "../src/rooms.rs"]
mod rooms;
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
#[path = "../src/slips.rs"]
mod slips;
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
#[expect(dead_code, reason = "no radio is a card here")]
mod urgent;
#[path = "../src/usb.rs"]
mod usb;
#[path = "../src/voice.rs"]
mod voice;
#[path = "../src/watch.rs"]
mod watch;

mod made {
    #![allow(dead_code, reason = "nothing here opens a part")]
    include!(concat!(env!("OUT_DIR"), "/modules.rs"));
}

use arena::Arena;
use beside::{beside, beyond};
use board::Board;
use cage::Seat;
use placed::Placed;
use platform::{
    app::{Around, Host, Likes, Locks},
    seldom::Seldom,
};
use ports::{
    app_secrets::AppSecrets,
    files::{Desks, OwnDesk},
    store::Store,
};
use report::Findings;
use rooms::{Rooms, Shelves};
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
    display: display::Wires,
    panel: Panel,
    serial: Serial,
    seat: Seat,
}

/// What this takes of the stack is free again after it, as in the firmware.
#[inline(never)]
fn start() -> SCB {
    let board = Board::take();
    let mut core = board.services.core;
    let seat = cage::start(&mut core, board.memory_protection);
    calendar::start(board.services.clock, board.services.saved);
    let shared: &Shared = defmt::unwrap!(cortex_m::singleton!(: Shared = board.shared));
    let parts = Parts {
        shared,
        card: board.card,
        display: board.display,
        panel: board.identity.panel,
        serial: board.identity.serial,
        seat,
    };
    interrupt::LCD.set_priority(interrupts::TASKS);
    EXECUTOR.start(interrupt::LCD).spawn(defmt::unwrap!(begin(parts)));
    core
}

static DEEDS: AtomicU32 = AtomicU32::new(0);

/// Apart from the first task, as in the firmware.
#[inline(never)]
fn card_keeper(card: board::Card, shared: &'static Shared, arena: &'static Arena) -> &'static card::Keeper {
    defmt::unwrap!(beyond!(card::Keeper, arena)).write(card::keeper(card.detect, shared))
}

/// Apart from the first task, as in the firmware.
#[inline(never)]
fn store(shared: &'static Shared, arena: &'static Arena) -> &'static Store {
    defmt::unwrap!(beyond!(Store, arena)).write(Store::new(&shared.flash, &shared.second_core))
}

/// As `skeleton` will: the first task starts the others, and what they share is only made for one executor.
#[embassy_executor::task]
async fn begin(parts: Parts) {
    // SAFETY: this is a task, so who asks is its executor.
    let tasks = unsafe { Spawner::for_current_executor() }.await;
    let Parts { shared, card, display, panel, serial, seat } = parts;
    let arena: &Arena = defmt::unwrap!(cortex_m::singleton!(: Arena = defmt::unwrap!(Arena::take())));
    let keeper = card_keeper(card, shared, arena);
    tasks.spawn(defmt::unwrap!(light::run(&shared.bus, &shared.motor)));
    tasks.spawn(defmt::unwrap!(feedback::run(&shared.motor, &shared.speaker)));
    tasks.spawn(defmt::unwrap!(card::run(keeper)));
    tasks.spawn(defmt::unwrap!(look_at_the_time()));
    let Desks { guest, device, .. } = platform::card::start(tasks, keeper, &Ticks);

    let around = Around {
        likes: &|| Likes {
            language: Language::English,
            turn: Turn::Landscape,
            hours: Hours::Day,
            order: Order::DayMonthYear,
            units: Units::Metric,
            name: Name::new("Flipper"),
            naming: Naming::default(),
            modules: Modules::default(),
        },
        battery: &|| Battery { percent: Some(80), is_charging: false },
        did: &|_| _ = DEEDS.fetch_add(1, Relaxed),
        serial,
        seldom: Seldom { arena },
    };
    // Nothing answers these but the store, which keeps what waits to be written: no app here locks anything.
    let store = store(shared, arena);
    let pool: &Pool = defmt::unwrap!(cortex_m::singleton!(: Pool = Pool::new()));
    let desk: &KeyDesk = defmt::unwrap!(cortex_m::singleton!(: KeyDesk = KeyDesk::new()));
    let secrets: &AppSecrets = defmt::unwrap!(cortex_m::singleton!(: AppSecrets = AppSecrets::new(store, pool)));
    let locks = Locks { secrets, slots: Keys::new(desk) };
    let host: &Host = defmt::unwrap!(cortex_m::singleton!(: Host = Host::new(arena, shared, seat, around, locks)));
    let shelves = platform::app::start(tasks, host, guest, &Ticks, store, [7; 32]);
    display::start(display, &shared.display_and_card, panel);
    let stage = Stage {
        shell: shell(host, arena),
        game: Game::default(),
        host,
        wish: light::Wish::default(),
        longest: Duration::MIN,
    };
    let all = Placed::new(arena, || try_all(stage, shared, arena, Mods::new(shelves.front), device));
    tasks.spawn(defmt::unwrap!(run(defmt::unwrap!(all))));
}

#[inline(never)]
#[expect(clippy::mut_from_ref, reason = "it is not made of the other")]
fn shell(host: &'static Host, arena: &'static Arena) -> &'static mut Shell<Beside<System<Rooms>, &'static Host>> {
    let mut settings = Settings { sound: Some(true), ..Settings::default() };
    settings.lock.after = LockAfter::Never;
    let place = defmt::unwrap!(beside!(Shell<Beside<System<Rooms>, &'static Host>>, arena));
    Shell::new_in(place, || Beside::new(System::new(Rooms(Shelves::start(arena, &made::MANIFEST))), host), settings)
}

/// How long a person looks at a new screen before a key counts, and a little more.
const SEEN: u32 = 350;

struct Ticks;

impl Clock for Ticks {
    fn now(&self) -> u64 {
        Instant::now().as_millis()
    }

    fn date(&self) -> Stamp {
        calendar::now()
    }

    fn poll_until(&self, cx: &mut Context<'_>, moment: u64) -> Poll<()> {
        if self.now() >= moment {
            return Poll::Ready(());
        }
        // A tick is no whole part of a millisecond, and the one that is right before it still says the one before.
        let moment = Instant::from_millis(moment) + Duration::from_ticks(1);
        embassy_time_driver::schedule_wake(moment.as_ticks(), cx.waker());
        Poll::Pending
    }
}

/// The longest that a task waited for its turn, in milliseconds.
static LONGEST_WAIT: AtomicU32 = AtomicU32::new(0);

#[embassy_executor::task]
async fn look_at_the_time() {
    loop {
        let moment = Instant::now() + Duration::from_millis(5);
        Timer::at(moment).await;
        LONGEST_WAIT.fetch_max(moment.elapsed().as_millis() as u32, Relaxed);
    }
}

/// The person, and what they have in their hand.
struct Stage {
    shell: &'static mut Shell<Beside<System<Rooms>, &'static Host>>,
    game: Game,
    host: &'static Host,
    wish: light::Wish,
    /// The longest that a picture took, to draw it and to send it.
    longest: Duration,
}

fn now() -> u32 {
    Instant::now().as_millis() as u32
}

impl Stage {
    async fn wait(&mut self, milliseconds: u32) {
        let end = Instant::now() + Duration::from_millis(milliseconds.into());
        while Instant::now() < end {
            select(self.host.did(), Timer::after_millis(10)).await;
            self.game.tick(self.shell, now());
            catch_up(self.shell);
            let wish = light::Wish::of(self.shell.says_now(), self.shell.is_lit());
            if wish != self.wish {
                self.wish = wish;
                light::wish(wish);
            }
            if self.shell.is_due() {
                display::is_free().await;
                let before = Instant::now();
                if let Some(picture) = self.shell.picture() {
                    display::show(picture).await;
                    self.longest = self.longest.max(before.elapsed());
                }
            }
        }
    }

    async fn press(&mut self, key: Button) {
        self.game.down(self.shell, key, now());
        self.wait(60).await;
        self.game.up(self.shell, key, now());
        self.wait(100).await;
    }

    async fn hold(&mut self, key: Button) {
        self.game.down(self.shell, key, now());
        self.wait(HOLD + 50).await;
        self.game.up(self.shell, key, now());
        self.wait(100).await;
    }

    /// From the last row of the quick panel, which is there while an app is open.
    async fn close_from_the_panel(&mut self) {
        self.hold(Button::Back).await;
        self.press(Button::Up).await;
        self.press(Button::Ok).await;
    }

    fn is_open(&self) -> bool {
        self.host.with(|visit| visit.is_open()) == Some(true)
    }

    /// Opens it, and does this once it shows something. It gives how it ended, and how long after that was done.
    async fn with<T>(
        &mut self,
        mods: &mut Mods<'_>,
        id: &str,
        act: impl AsyncFnOnce(&mut Self) -> T,
    ) -> (Result<Option<Next>, Trouble>, u32, T) {
        self.with_file(mods, id, None, act).await
    }

    async fn with_file<T>(
        &mut self,
        mods: &mut Mods<'_>,
        id: &str,
        file: Option<&str>,
        act: impl AsyncFnOnce(&mut Self) -> T,
    ) -> (Result<Option<Next>, Trouble>, u32, T) {
        let (has_opened, is_over) = (Cell::new(false), Cell::new(false));
        let app = async {
            let key = Key::Mod(id_of(id));
            let end = mods.open(&key, file).await;
            if !has_opened.get() {
                // Whoever presses the keys would wait for it for ever.
                Findings.is(id, false);
                Findings.is(Text::<56>::from_format(format_args!("  {end:?}")).as_str(), false);
                Findings.end();
            }
            is_over.set(true);
            (end, Instant::now())
        };
        let person = async {
            while !self.is_open() {
                self.wait(20).await;
            }
            has_opened.set(true);
            // What was pressed before the person can have seen it does nothing.
            self.wait(SEEN).await;
            let done = act(self).await;
            let was = Instant::now();
            // The shell goes on meanwhile, because the memory of its screens comes back before whoever asked hears the end.
            while !is_over.get() {
                self.wait(10).await;
            }
            (was, done)
        };
        let ((end, ended), (was, done)) = join(app, person).await;
        self.wait(50).await;
        (end, ended.saturating_duration_since(was).as_millis() as u32, done)
    }
}

fn id_of(id: &str) -> Text<32> {
    defmt::unwrap!(Text::whole(id))
}

fn path(path: &str) -> Path<'_> {
    defmt::unwrap!(Path::named(path).ok())
}

const DEED: &str = "/ext/apps_data/hostile/deed";
const FOUND: &str = "/ext/apps_data/hostile/found";
const CLOCK: &str = "/ext/apps_data/hostile/clock";
const SECRET: &str = "/ext/apps_data/other/secret.txt";

/// What the one from nowhere does with the next key.
async fn ask_for(files: &mut Files<'_>, deed: &str) {
    let mut saving = defmt::unwrap!(files.save(path(DEED)).await.ok());
    defmt::unwrap!(saving.write(deed.as_bytes()).await.ok());
    defmt::unwrap!(saving.finish().await.ok());
}

/// Red, green, blue and the display, as the part has them.
async fn lights(shared: &Shared) -> [u8; 4] {
    let [blue, green, red] = defmt::unwrap!(shared.bus.read(ADDRESS, 0x02).await);
    let [display] = defmt::unwrap!(shared.bus.read(ADDRESS, 0x0e).await);
    let [by] = defmt::unwrap!(shared.bus.read(ADDRESS, engine::BY_ENGINE[0]).await);
    let mut colors = [red, green, blue];
    if by == engine::BY_ENGINE[1] {
        for (engine, color) in (0..).zip(&mut colors) {
            // The register still says where the light began to go out.
            let program = Program::fade(engine, *color, light::GOES_OUT);
            let [register, commands @ ..] = program.bytes() else { continue };
            let there: [u8; 32] = defmt::unwrap!(shared.bus.read(ADDRESS, *register).await);
            if there[..commands.len()] == *commands {
                *color = 0;
            }
        }
    }
    let [red, green, blue] = colors;
    [red, green, blue, display]
}

fn is_vibrating() -> bool {
    pac::GPIOA.odr().read().odr(8) == pac::gpio::vals::Odr::High
}

/// What the whole trial keeps is in the arena. In a task it would take of the stack, for good.
#[embassy_executor::task]
async fn run(all: Placed<'static>) {
    all.await;
}

async fn try_all(
    mut stage: Stage,
    shared: &'static Shared,
    arena: &'static Arena,
    mut mods: Mods<'static>,
    desk: OwnDesk,
) {
    const BROKE: Result<Option<Next>, Trouble> = Err(Trouble::Refused(Refusal::Broke));
    let mut desk = desk;
    let mut files = Files::new(desk.card());
    let (stage, mods, found) = (&mut stage, &mut mods, &mut Findings);
    let all = arena.free();
    stage.wait(500).await;

    let before = Instant::now();
    let count = list(mods).await;
    found.is("the list has the apps of the card", count > 1);
    let took = before.elapsed().as_millis() as u32;
    found.is("  in 25 ms for each, the first time", took < 25 * count);
    found.check("  in ms", took, took);
    let before = Instant::now();
    found.check("  and the same ones again", list(mods).await, count);
    let took = before.elapsed().as_millis() as u32;
    found.check("  in ms", took, took);
    for id in ["counter", "hostile"] {
        let key = Key::Mod(id_of(id));
        found.is("nobody allowed it yet", mods.open(&key, None).await == Err(Trouble::Unsigned));
        found.is("  and then somebody did", mods.trust(&key, Kin::Another).await == Ok(()));
    }

    let before = Instant::now();
    let (end, _, (opened, felt)) = stage
        .with(mods, "counter", async |stage| {
            let opened = before.elapsed() - Duration::from_millis(SEEN.into());
            // It is only felt when the person wants that.
            for key in [Button::Down, Button::Ok, Button::Back] {
                stage.press(key).await;
            }
            stage.game.down(stage.shell, Button::Up, now());
            stage.wait(30).await;
            let felt = is_vibrating();
            stage.game.up(stage.shell, Button::Up, now());
            stage.wait(200).await;
            found.keep(&stage.shell.draw());
            let felt = felt && !is_vibrating();
            stage.press(Button::Back).await;
            (opened, felt)
        })
        .await;
    let opened = opened.as_millis() as u32;
    found.is("Counter opens in half a second", opened < 500);
    found.check("  in ms", opened, opened);
    found.is("  is felt for a moment", felt);
    found.is("  and closes with Back", end == Ok(None) && !stage.shell.app().has_mod());
    found.check("  bytes free after it", arena.free() as u32, all as u32);

    ask_for(&mut files, "/perform").await;
    let is_heard = || shared.speaker.try_take().is_none();
    let (end, _, (on, under, back)) = stage
        .with(mods, "hostile", async |stage| {
            stage.press(Button::Right).await;
            stage.wait(300).await;
            let on = (is_heard(), is_vibrating(), lights(shared).await);
            stage.hold(Button::Back).await;
            stage.wait(300).await;
            found.keep(&stage.shell.draw());
            let under = (is_heard(), is_vibrating(), lights(shared).await[2]);
            stage.press(Button::Back).await;
            stage.wait(300).await;
            let back = (is_heard(), is_vibrating(), lights(shared).await[2]);
            stage.close_from_the_panel().await;
            (on, under, back)
        })
        .await;
    found.is("an app has the speaker, the motor and the lights", on == (true, true, [10, 20, 200, 127]));
    found.is("  the quick panel takes them", under == (false, false, 0));
    found.is("  and then only what stays is back", back == (false, false, 200));
    found.is("  it closes from the panel", end == Ok(None) && lights(shared).await[2] == 0);
    found.check("  the dolphin heard of it", DEEDS.load(Relaxed), 1);

    ask_for(&mut files, "/look around").await;
    let (end, ..) = stage
        .with(mods, "hostile", async |stage| {
            stage.press(Button::Right).await;
            stage.wait(300).await;
            stage.press(Button::Back).await;
        })
        .await;
    let is_there = files.stat(path(SECRET)).await.is_ok_and(|info| info.size == 6);
    found.is("an app gets nothing of another", end == Ok(None) && is_there);
    found.is("  and saves in its own folder", files.delete(path(FOUND)).await.is_ok());

    let (end, ..) = stage.with_file(mods, "hostile", Some(SECRET), async |stage| stage.press(Button::Back).await).await;
    let has_read = files.stat(path(FOUND)).await.is_ok_and(|info| info.size == 6);
    found.is("an app reads what it is opened with", end == Ok(None) && has_read);
    found.is("  and keeps what it wants of it", files.delete(path(FOUND)).await.is_ok());

    ask_for(&mut files, "/know").await;
    let (end, ..) = stage
        .with(mods, "hostile", async |stage| {
            stage.press(Button::Right).await;
            calendar::set(Stamp { year: 2026, month: 12, day: 26, hour: 12, minute: 0, second: 0 });
            stage.wait(300).await;
            stage.press(Button::Back).await;
        })
        .await;
    found.is("an app has the version, the log and a fast clock", files.delete(path(FOUND)).await.is_ok());
    found.is("  and hears that the clock was set", end == Ok(None) && files.delete(path(CLOCK)).await.is_ok());

    ask_for(&mut files, "/lead").await;
    let (end, ..) = stage.with(mods, "hostile", async |stage| stage.press(Button::Right).await).await;
    let leads = end.ok().flatten().is_some_and(|next| next.file.as_str() == DEED && next.comes_back);
    found.is("an app leads to a file", leads && !stage.shell.app().has_mod());

    let mut is_right = false;
    let tell = &mut |fact: Fact<'_>| is_right = (fact.name, fact.value) == ("Kept", "secret");
    let is_known = mods.explain(Protocol::Slix, SECRET, tell).await;
    found.is("an app explains a card and does not open", is_known == Ok(true) && is_right && !stage.is_open());

    // What it waits for the card comes on top of the two seconds that it has.
    for (deed, longest) in [("/panic", 300), ("/loop", 2_600), ("/long save", 20_000)] {
        ask_for(&mut files, deed).await;
        let (end, took, ()) = stage
            .with(mods, "hostile", async |stage| {
                stage.press(Button::Right).await;
                while stage.is_open() {
                    stage.wait(20).await;
                }
            })
            .await;
        found.is(deed, end == BROKE && took < longest && !stage.shell.app().has_mod());
    }
    let (end, took, ()) = stage
        .with(mods, "hostile", async |stage| {
            stage.press(Button::Right).await;
            stage.close_from_the_panel().await;
        })
        .await;
    found.is("one that hangs closes from the panel", end == Ok(None) && took < 2_100);

    ask_for(&mut files, "/read on").await;
    let before = Instant::now();
    let (end, _, took) = stage
        .with(mods, "hostile", async |stage| {
            while files.stat(path(FOUND)).await.is_err() {
                stage.wait(500).await;
            }
            let took = before.elapsed();
            found.keep(&stage.shell.draw());
            stage.press(Button::Back).await;
            took
        })
        .await;
    found.is("one reads 20,000 times", end == Ok(None));
    let seconds = took.as_secs() as u32;
    found.check("  in seconds", seconds, seconds);

    found.check("the list is the same after all of that", list(mods).await, count);
    let (end, ..) = stage.with(mods, "counter", async |stage| stage.press(Button::Back).await).await;
    found.is("the next one opens and closes", end == Ok(None));
    found.check("bytes free at the end", arena.free() as u32, all as u32);
    let longest = stage.longest.as_millis() as u32;
    found.check("ms for the slowest picture", longest, longest);
    let longest = LONGEST_WAIT.load(Relaxed);
    found.check("ms that a task waited for its turn at most", longest, longest);
    Findings.end();
}

async fn list(mods: &mut Mods<'_>) -> u32 {
    let mut has_hostile = false;
    let count = mods
        .list(Among::All, 0, &mut |found| {
            has_hostile |= found.key == Key::Mod(id_of("hostile"));
            ControlFlow::Continue(())
        })
        .await;
    if has_hostile { count.unwrap_or(0).into() } else { 0 }
}
