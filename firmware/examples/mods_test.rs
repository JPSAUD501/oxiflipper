// SPDX-License-Identifier: GPL-3.0-only

//! Opens apps from the card as the device does: found in the list, allowed, inside the real shell and on the display, with
//! the light, the motor and the speaker. One of them is firmware/apps/examples/hostile.rs, which does what a file in its
//! folder says. scripts/mods-test/run.py makes the card and runs this in the emulator.

#![no_std]
#![no_main]
#![allow(dead_code, unfulfilled_lint_expectations, reason = "it takes the files of the firmware, and not all in them")]

use core::{
    alloc::Layout,
    arch::asm,
    cell::{Cell, RefCell},
    mem::{self, MaybeUninit},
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
    identity::{Panel, Serial},
    light::ADDRESS,
};
use oxiflipper_ports::{
    Clock, Files, Path, Store, Unkept,
    mods::{Among, Key, Mods, Next, Refusal, Trouble},
};
use oxiflipper_sandbox::{Beside, Door as _, Game, Vault, catch_up};
use oxiflipper_storage::Stamp;
use oxiflipper_ui::{App as _, Settings, Shell, settings::LockAfter};
use panic_probe as _;

#[path = "../src/arena.rs"]
mod arena;
#[path = "../src/bench.rs"]
mod bench;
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
#[path = "../src/display.rs"]
mod display;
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
#[path = "../src/keys.rs"]
mod keys;
#[path = "../src/light.rs"]
mod light;
#[path = "../src/log.rs"]
mod log;
#[path = "../src/platform/mod.rs"]
mod platform;
#[path = "../src/ports/mod.rs"]
mod ports;
#[path = "../src/power.rs"]
mod power;
#[path = "../src/radios/mod.rs"]
mod radios;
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
#[path = "../src/strip.rs"]
mod strip;
#[path = "../src/time.rs"]
mod time;
#[path = "../src/turns.rs"]
mod turns;
#[path = "../src/usb.rs"]
mod usb;
#[path = "../src/voice.rs"]
mod voice;
#[path = "../src/watch.rs"]
mod watch;

use arena::Arena;
use board::Board;
use cage::Seat;
use display::Display;
use platform::app::{Around, Host, Likes};
use ports::files::{Desks, OwnDesk};
use report::Findings;
use shared::{DisplayAndCard, Shared};
use turns::Turns;

static EXECUTOR: InterruptExecutor = InterruptExecutor::new();

#[interrupt]
fn LCD() {
    // SAFETY: only this interrupt calls it, and it is masked until `start`.
    unsafe { EXECUTOR.on_interrupt() }
}

#[cortex_m_rt::entry]
fn main() -> ! {
    let (mut core, parts) = start();
    let (arena, host) = host(parts.shared, parts.seat, parts.serial);
    let (mut place, mut made) = (Some(place(arena)), None);
    with_room(arena, &mut || made = place.take().map(|place| shell(place, host)));
    let shell = defmt::unwrap!(made);
    interrupt::LCD.set_priority(interrupts::TASKS);
    EXECUTOR.start(interrupt::LCD).spawn(defmt::unwrap!(begin(parts.wires, Made { arena, host, shell })));
    loop {
        cage::run_next();
        sleep::rest(&mut core, cage::is_wanted);
    }
}

struct Parts {
    shared: &'static Shared,
    wires: Wires,
    serial: Serial,
    seat: Seat,
}

/// What is made while the stack is still empty.
struct Made {
    arena: &'static Arena,
    host: &'static Host,
    shell: &'static mut Whole,
}

// SAFETY: `main` makes it before the executor starts, gives it to the first task and keeps nothing of it.
unsafe impl Send for Made {}

struct Wires {
    shared: &'static Shared,
    keeper: &'static card::Keeper,
    display: display::Wires,
    panel: Panel,
}

/// What this takes of the stack is free again after it, as in the firmware. The tasks begin after that.
#[inline(never)]
fn start() -> (SCB, Parts) {
    let board = Board::take();
    let mut core = board.services.core;
    let seat = cage::start(&mut core, board.memory_protection);
    calendar::start(board.services.clock, board.services.saved);
    let shared: &Shared = defmt::unwrap!(cortex_m::singleton!(: Shared = board.shared));
    let keeper: &card::Keeper =
        defmt::unwrap!(cortex_m::singleton!(: card::Keeper = card::keeper(board.card.detect, shared)));
    let wires = Wires { shared, keeper, display: board.display, panel: board.identity.panel };
    let parts = Parts { shared, wires, serial: board.identity.serial, seat };
    (core, parts)
}

static DEEDS: AtomicU32 = AtomicU32::new(0);

/// As `skeleton` will: the first task starts the others, and what they share is only made for one executor.
#[embassy_executor::task]
async fn begin(wires: Wires, made: Made) {
    // SAFETY: this is a task, so who asks is its executor.
    let tasks = unsafe { Spawner::for_current_executor() }.await;
    let Wires { shared, keeper, display, panel } = wires;
    let Made { arena, host, shell } = made;
    tasks.spawn(defmt::unwrap!(light::run(&shared.bus, &shared.motor)));
    tasks.spawn(defmt::unwrap!(feedback::run(&shared.motor, &shared.speaker)));
    tasks.spawn(defmt::unwrap!(card::run(keeper)));
    tasks.spawn(defmt::unwrap!(look_at_the_time()));
    let Desks { guest, device, .. } = platform::card::start(tasks, keeper, &Ticks);

    let store: &Room = defmt::unwrap!(cortex_m::singleton!(: Room = Room(RefCell::new([0; Vault::LENGTH]))));
    let shelves = platform::app::start(tasks, host, guest, &Ticks, store);
    let display = defmt::unwrap!(Display::start(display, &shared.display_and_card, panel).await);
    let stage = Stage {
        shell,
        game: Game::default(),
        host,
        display,
        bus: &shared.display_and_card,
        wish: light::Wish::default(),
        longest: Duration::MIN,
    };
    tasks.spawn(defmt::unwrap!(try_all(stage, shared, arena, Mods::new(shelves.front), device)));
}

#[inline(never)]
fn host(shared: &'static Shared, seat: Seat, serial: Serial) -> (&'static Arena, &'static Host) {
    let arena: &Arena = defmt::unwrap!(cortex_m::singleton!(: Arena = defmt::unwrap!(Arena::take())));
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
    };
    let host: &Host = defmt::unwrap!(cortex_m::singleton!(: Host = Host::new(arena, shared, seat, around)));
    (arena, host)
}

/// Does this with 48 KB of the arena as the stack. The first screen and what is around it need more than there is, for
/// as long as they are made.
fn with_room(arena: &Arena, mut act: &mut dyn FnMut()) {
    extern "C" fn go(act: &mut &mut dyn FnMut()) {
        act();
    }
    let layout = defmt::unwrap!(Layout::from_size_align(48 * 1024, 8).ok());
    let mut room = defmt::unwrap!(arena.block(layout));
    let top = room.bytes().as_mut_ptr_range().end;
    // SAFETY: no task runs yet, so nobody else is on the stack that waits. `room` is ours until this is over, and its end
    // is where a stack can begin. r4 outlives the call, and the stack is again where it was after it.
    unsafe {
        asm!(
            "mov r4, sp",
            "mov sp, {top}",
            "blx {go}",
            "mov sp, r4",
            top = in(reg) top,
            go = in(reg) go as extern "C" fn(&mut &mut dyn FnMut()),
            inout("r0") &raw mut act => _,
            out("r1") _, out("r2") _, out("r3") _, out("r4") _, out("r12") _, out("lr") _,
            out("d0") _, out("d1") _, out("d2") _, out("d3") _, out("d4") _, out("d5") _, out("d6") _, out("d7") _,
        );
    }
}

type Whole = Shell<Beside<System, &'static Host>>;

/// In the arena, because there is no other room for it.
#[expect(clippy::mut_from_ref, reason = "it is not made of the other")]
fn place(arena: &'static Arena) -> &'static mut MaybeUninit<Whole> {
    let block = defmt::unwrap!(arena.block(Layout::new::<Whole>()));
    // SAFETY: the block has the size of one, begins where one can, and is only ours. It is never given back.
    let place = unsafe { block.start().cast::<MaybeUninit<Whole>>().as_mut() };
    mem::forget(block);
    place
}

#[inline(never)]
fn shell(place: &'static mut MaybeUninit<Whole>, host: &'static Host) -> &'static mut Whole {
    let mut settings = Settings { sound: Some(true), ..Settings::default() };
    settings.lock.after = LockAfter::Never;
    Shell::new_in(place, || Beside::new(System::default(), host), settings)
}

/// It only has what the mods keep on the device, and forgets that at the end.
struct Room(RefCell<[u8; Vault::LENGTH]>);

impl Store for Room {
    fn show(&self, _: &str, text: &mut dyn FnMut(&[u8])) {
        let kept = self.0.borrow();
        if *kept != [0; _] {
            text(&*kept);
        }
    }

    fn keep(&self, _: &str, fill: &mut dyn FnMut(&mut [u8]) -> usize) -> Result<(), Unkept> {
        let mut fresh = [0; Vault::LENGTH];
        if fill(&mut fresh) != fresh.len() {
            return Err(Unkept);
        }
        *self.0.borrow_mut() = fresh;
        Ok(())
    }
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
    shell: &'static mut Whole,
    game: Game,
    host: &'static Host,
    display: Display,
    bus: &'static Turns<DisplayAndCard>,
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
            let wish = light::Wish { color: self.shell.light(), is_display_lit: self.shell.is_lit() };
            if wish != self.wish {
                self.wish = wish;
                light::wish(wish);
            }
            if self.shell.is_due() {
                let turn = self.bus.take().await;
                let before = Instant::now();
                if let Some(picture) = self.shell.picture() {
                    defmt::unwrap!(self.display.show(turn, picture));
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
        let has_opened = Cell::new(false);
        let app = async {
            let key = Key::Mod(id_of(id));
            let end = mods.open(&key, file).await;
            if !has_opened.get() {
                // Whoever presses the keys would wait for it for ever.
                Findings.is(id, false);
                Findings.is(Text::<56>::from_format(format_args!("  {end:?}")).as_str(), false);
                Findings.end();
            }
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
            (Instant::now(), done)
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
    [red, green, blue, display]
}

fn is_vibrating() -> bool {
    pac::GPIOA.odr().read().odr(8) == pac::gpio::vals::Odr::High
}

#[embassy_executor::task]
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
    found.is("  in a second at most", took < 1_000);
    found.check("  in ms", took, took);
    for id in ["counter", "hostile"] {
        let key = Key::Mod(id_of(id));
        found.is("nobody allowed it yet", mods.open(&key, None).await == Err(Trouble::Unsigned));
        found.is("  and then somebody did", mods.trust(&key).await == Ok(()));
    }

    let before = Instant::now();
    let (end, _, (opened, felt)) = stage
        .with(mods, "counter", async |stage| {
            let opened = before.elapsed() - Duration::from_millis(SEEN.into());
            stage.press(Button::Right).await;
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

    for (deed, longest) in [("/panic", 300), ("/loop", 2_600)] {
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
